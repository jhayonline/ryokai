//! The steward.
//!
//! Provisions managed datastores, and takes them away when a customer is done with
//! them. Backups and restores follow.
//!
//! A separate component from the controller rather than more work inside it, because
//! the two hold different and unusually dangerous credentials. The controller holds
//! the Kubernetes API; this additionally holds superuser on the cluster storing every
//! customer's data. Merging them would put a bug in revision reconciliation behind
//! the credential that can read every tenant database.
//!
//! What it writes into Kubernetes is two objects per datastore: the connection Secret
//! in the environment's namespace, and the policy in the data namespace that admits
//! that environment. And, for as long as they are needed, what restores and release
//! checks run on. Ownership is split by object rather than
//! by namespace, which is the only split that keeps two writers from overwriting one
//! another.

use anyhow::{Context, Result};
use std::time::Duration as StdDuration;

use naming::CACHE_SERVICE;
use ryokai_steward::{checks, cluster, metrics, naming, provision, restore, secrets, store};
use store::{Pending, PendingRestore, Store};
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> Result<()> {
    // rustls refuses to pick a cryptography backend for you when more than one could
    // apply, and the failure is a panic on the first TLS handshake — which is the
    // first call to the Kubernetes API, several seconds into a process that otherwise
    // looked healthy. Chosen here, at startup, where a mistake is immediate.
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("a TLS backend was already installed"))?;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_steward=info,warn".into()),
        )
        .init();

    let database_url = std::env::var("RYOKAI_STEWARD_DATABASE_URL")
        .context("RYOKAI_STEWARD_DATABASE_URL is not set")?;

    // Superuser on the shared tenant cluster. The one credential that makes this
    // process worth isolating from everything else.
    let admin_url =
        std::env::var("RYOKAI_TENANT_ADMIN_URL").context("RYOKAI_TENANT_ADMIN_URL is not set")?;

    // The administrative user on the shared cache. Its own account rather than
    // Valkey's default one, which this cluster switches off: an unauthenticated
    // account with every key on a box holding every customer's cache is the worst
    // default in the system to inherit.
    let cache_admin_url =
        std::env::var("RYOKAI_CACHE_ADMIN_URL").context("RYOKAI_CACHE_ADMIN_URL is not set")?;

    let region = std::env::var("RYOKAI_REGION").unwrap_or_else(|_| "accra-1".to_owned());

    let data_namespace =
        std::env::var("RYOKAI_DATA_NAMESPACE").unwrap_or_else(|_| "ryokai-data".to_owned());

    let shared_cluster =
        std::env::var("RYOKAI_SHARED_CLUSTER").unwrap_or_else(|_| "tenant-shared".to_owned());

    let interval: u64 = std::env::var("RYOKAI_POLL_SECONDS")
        .unwrap_or_else(|_| "15".to_owned())
        .parse()
        .context("RYOKAI_POLL_SECONDS must be a whole number of seconds")?;

    let store = Store::connect(&database_url).await?;
    let kube = kube::Client::try_default()
        .await
        .context("building a Kubernetes client")?;

    let gauges = std::sync::Arc::new(metrics::Metrics::default());
    metrics::serve(
        std::sync::Arc::clone(&gauges),
        std::env::var("RYOKAI_METRICS_LISTEN").unwrap_or_else(|_| "0.0.0.0:9107".to_owned()),
    );

    let settings = Settings {
        admin_url,
        region,
        data_namespace,
        shared_cluster,
        cache_admin_url,
        recovery_storage: std::env::var("RYOKAI_RECOVERY_STORAGE")
            .unwrap_or_else(|_| "4Gi".to_owned()),
        check_limits: checks::Limits {
            bytes: whole_number("RYOKAI_CHECK_COPY_MEGABYTES", 512)? * 1024 * 1024,
            at_once: whole_number("RYOKAI_CHECK_COPIES_AT_ONCE", 2)?,
        },
    };

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut ticker = tokio::time::interval(StdDuration::from_secs(interval));

    tracing::info!(
        interval,
        region = %settings.region,
        cluster = %settings.shared_cluster,
        "steward started"
    );

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if let Err(error) = pass(&store, &kube, &settings, &gauges).await {
                    // Logged and retried. Nothing here is left half-applied by a
                    // failed pass: every datastore is claimed before work starts and
                    // either reaches `available` or is recorded as failed with the
                    // reason, so the next pass sees a state rather than a guess.
                    //
                    // `{error:#}` rather than `%error`, because anyhow's plain
                    // Display shows only the outermost context — "recording a backup"
                    // without the database error that explains it, which is the half
                    // worth having at three in the morning.
                    tracing::error!(error = format!("{error:#}"), "a steward pass failed");
                }
            }
            _ = terminate.recv() => break,
            _ = interrupt.recv() => break,
        }
    }

    tracing::info!("steward stopped");
    Ok(())
}

#[derive(Debug)]
struct Settings {
    admin_url: String,
    region: String,
    data_namespace: String,
    shared_cluster: String,
    /// How the steward reaches the shared cache to manage its users.
    cache_admin_url: String,
    /// How much disk a recovered copy of the shared cluster is given.
    ///
    /// It holds every customer's data as of the recovery target, so it needs what the
    /// shared cluster needs rather than what one customer's database needs.
    recovery_storage: String,
    /// How much may be copied for releases being checked.
    check_limits: checks::Limits,
}

fn whole_number(name: &str, default: i64) -> Result<i64> {
    std::env::var(name).map_or(Ok(default), |value| {
        value
            .parse()
            .ok()
            .filter(|number| *number > 0)
            .with_context(|| format!("{name} must be a whole number above zero"))
    })
}

async fn pass(
    store: &Store,
    kube: &kube::Client,
    settings: &Settings,
    gauges: &metrics::Metrics,
) -> Result<()> {
    let pending = store.pending(&settings.region).await?;

    gauges.pending.set(pending.len() as u64);

    for datastore in pending {
        let going = datastore.status == "deleting";

        let outcome = if going {
            remove(store, kube, settings, &datastore).await
        } else {
            create(store, kube, settings, &datastore).await
        };

        if let Err(error) = outcome {
            // One datastore's failure is recorded against that datastore and the pass
            // continues. A customer whose database could not be created should not
            // also stop every other customer's from being created.
            gauges.failures.add(1);

            tracing::error!(
                datastore = %datastore.id,
                engine = %datastore.engine,
                %error,
                "could not provision a datastore"
            );

            store
                .mark_failed(datastore.id, &format!("{error:#}"))
                .await?;
        }
    }

    // Its errors stop here: they say nothing about the databases and backups below.
    let cluster = checks::Cluster {
        kube,
        admin_url: &settings.admin_url,
        cache_admin_url: &settings.cache_admin_url,
        data_namespace: &settings.data_namespace,
        shared_cluster: &settings.shared_cluster,
    };
    if let Err(error) = checks::pass(
        store,
        &cluster,
        &settings.region,
        settings.check_limits,
        gauges,
    )
    .await
    {
        gauges.check_errors.add(1);
        tracing::error!("could not look after release checks: {error:#}");
    }

    // The path into the data namespace, re-asserted for every datastore that should
    // have one. Written once at provisioning it was right once: widening it to cover
    // the cache's port left every database created before that change admitted on the
    // old rule, with nothing to notice or correct it.
    for (id, environment_id) in store.admitted(&settings.region).await? {
        cluster::admit_environment(
            kube,
            &settings.data_namespace,
            id,
            &ryokai_shared::naming::environment_namespace(environment_id),
        )
        .await?;
    }

    // What the operator has backed up, recorded against the datastores it covers.
    // Walked afresh every pass rather than remembered: the unique index is what makes
    // that cheap, and a steward that kept its own high-water mark would miss every
    // backup taken while it was restarting.
    record_backups(store, kube, settings, gauges).await?;

    // Restores after provisioning, because a restore's target is an ordinary
    // datastore and has to exist before anything can be copied into it.
    let restores = store.pending_restores(&settings.region).await?;
    gauges.restoring.set(restores.len() as u64);

    for restore in restores {
        if let Err(error) = advance(store, kube, settings, &restore, gauges).await {
            gauges.restore_failures.add(1);

            tracing::error!(
                restore = %restore.id,
                %error,
                "a restore could not be advanced"
            );

            // However it failed. If this does too, the writer's password still expires.
            if let Err(error) = restore::forget_logins(
                kube,
                &settings.admin_url,
                &settings.data_namespace,
                restore.id,
            )
            .await
            {
                tracing::error!(
                    restore = %restore.id,
                    "could not remove a failed restore's logins: {error:#}"
                );
            }

            store
                .fail_restore(restore.id, &format!("{error:#}"))
                .await?;
        }
    }

    gauges.last_pass.touch();
    Ok(())
}

/// Writes one row per datastore for every backup the operator has completed.
///
/// A physical backup is of a cluster, not a database: one object covers every
/// customer sharing it. Each of them gets a row pointing at the same object, which is
/// what makes retention a per-customer figure and lets row-level security answer
/// "which backups are mine" without reaching into anything operational.
async fn record_backups(
    store: &Store,
    kube: &kube::Client,
    settings: &Settings,
    gauges: &metrics::Metrics,
) -> Result<()> {
    let backups =
        cluster::completed_backups(kube, &settings.data_namespace, &settings.shared_cluster)
            .await?;

    if backups.is_empty() {
        return Ok(());
    }

    let datastores = store.datastores_on(&settings.shared_cluster).await?;

    for (id, workspace_id, retention_days) in datastores {
        for backup in &backups {
            // A backup taken before a datastore existed is not a point that datastore
            // can be restored to. Recording one would offer a customer a moment at
            // which their database was not there.
            let written = store
                .record_backup(&store::RecordedBackup {
                    datastore_id: id,
                    workspace_id,
                    kind: &backup.kind,
                    object_key: &backup.object_key,
                    started_at: backup.started_at,
                    completed_at: backup.completed_at,
                    retention_days,
                })
                .await?;

            if written {
                gauges.backups.add(1);
                tracing::info!(
                    datastore = %id,
                    kind = %backup.kind,
                    object = %backup.object_key,
                    "backup recorded"
                );
            }
        }
    }

    Ok(())
}

/// Moves one restore one step further, and no further.
///
/// Each pass does whatever the next thing is and returns. Recovering a cluster takes
/// minutes, and a steward sitting inside one is a steward not provisioning anybody
/// else's database — so the state lives in the cluster and in the row, and this reads
/// it afresh every time.
async fn advance(
    store: &Store,
    kube: &kube::Client,
    settings: &Settings,
    restore: &PendingRestore,
    gauges: &metrics::Metrics,
) -> Result<()> {
    // Nowhere to put it yet. The target is an ordinary datastore and the ordinary
    // path above is making it; this waits rather than racing it.
    if restore.target_status != "available" {
        return Ok(());
    }

    restore::ensure_recovery_cluster(
        kube,
        &settings.data_namespace,
        restore.id,
        &restore.source_cluster,
        restore.recovery_target,
        &settings.recovery_storage,
    )
    .await?;

    if !restore::recovery_ready(kube, &settings.data_namespace, restore.id).await? {
        tracing::debug!(restore = %restore.id, "waiting for the recovered cluster");
        return Ok(());
    }

    restore::ensure_copy_job(kube, &settings.admin_url, &settings.data_namespace, restore).await?;

    match restore::copy_progress(kube, &settings.data_namespace, restore.id).await? {
        restore::Progress::Working => Ok(()),

        restore::Progress::Done => {
            // Not `?`, which would call a restore that worked a failure. Tried again on
            // the next pass.
            if let Err(error) = restore::forget_logins(
                kube,
                &settings.admin_url,
                &settings.data_namespace,
                restore.id,
            )
            .await
            {
                tracing::error!(restore = %restore.id, "could not remove a restore's logins: {error:#}");
                return Ok(());
            }

            // The copy is out, so the second copy of every customer's data can go.
            // Leaving one standing after a restore is both a bill and a thing to
            // steal.
            restore::discard_recovery(kube, &settings.data_namespace, restore.id).await?;
            store.finish_restore(restore.id).await?;
            gauges.restores.add(1);

            tracing::info!(
                restore = %restore.id,
                target = %restore.target_datastore_id,
                recovered_to = %restore.recovery_target,
                "restore complete"
            );

            Ok(())
        }

        restore::Progress::Failed(reason) => {
            restore::discard_recovery(kube, &settings.data_namespace, restore.id).await?;
            anyhow::bail!("{reason}")
        }
    }
}

/// Brings one datastore into being.
async fn create(
    store: &Store,
    kube: &kube::Client,
    settings: &Settings,
    datastore: &Pending,
) -> Result<()> {
    // Only one steward gets past here for a given datastore. A row already
    // `provisioning` is one this process was interrupted part-way through, which is
    // safe to redo because every step below is idempotent — so it needs no claim, and
    // taking one would mean a crashed pass could never be picked up again.
    if datastore.status != "provisioning" && !store.claim(datastore.id).await? {
        return Ok(());
    }

    if datastore.engine == "valkey" {
        return create_cache(store, kube, settings, datastore).await;
    }

    let database = naming::database_name(datastore.id);
    let role = naming::role_name(datastore.id);
    let password = secrets::password();

    let (admin, connection) = tokio_postgres::connect(&settings.admin_url, tokio_postgres::NoTls)
        .await
        .context("connecting to the shared cluster as administrator")?;

    let handle = tokio::spawn(async move {
        if let Err(error) = connection.await {
            tracing::debug!(%error, "administrative connection closed");
        }
    });

    provision::create_postgres(&admin, &database, &role, &password).await?;
    handle.abort();

    // The public schema is closed from inside the database rather than from the
    // cluster, because schema privileges live there. A second connection, to the
    // database just created.
    let inside_url = provision::swap_database(&settings.admin_url, &database)?;

    let (inside, connection) = tokio_postgres::connect(&inside_url, tokio_postgres::NoTls)
        .await
        .context("connecting to the new database as administrator")?;

    let handle = tokio::spawn(async move {
        if let Err(error) = connection.await {
            tracing::debug!(%error, "administrative connection closed");
        }
    });

    provision::harden_postgres(&inside, &role).await?;
    handle.abort();

    // The network policy before the connection string. An application that finds its
    // variable and cannot open a socket looks broken; one that has no variable yet is
    // simply not finished, which is what it is.
    cluster::admit_environment(
        kube,
        &settings.data_namespace,
        datastore.id,
        &datastore.namespace,
    )
    .await?;

    let host = format!(
        "{}-rw.{}.svc.cluster.local",
        settings.shared_cluster, settings.data_namespace
    );

    let url = secrets::postgres_url(&role, &password, &host, &database);
    let variable = naming::variable_name(&datastore.name, &datastore.engine);

    cluster::put_connection(kube, &datastore.namespace, &variable, &url).await?;

    // Recorded last. Until this row says `available` the controller injects nothing,
    // so a crash anywhere above leaves a database nobody is pointed at rather than an
    // environment pointed at a database that is not ready.
    store
        .mark_available(datastore.id, &settings.shared_cluster, &database, &role)
        .await?;

    tracing::info!(
        datastore = %datastore.id,
        environment = %datastore.environment_id,
        name = %datastore.name,
        variable = %variable,
        "datastore available"
    );

    Ok(())
}

/// Brings one cache into being.
///
/// Shorter than its database counterpart because there is less to take away: a Valkey
/// user starts with nothing, so the wall is built rather than dismantled — one user,
/// confined to one key prefix.
async fn create_cache(
    store: &Store,
    kube: &kube::Client,
    settings: &Settings,
    datastore: &Pending,
) -> Result<()> {
    let user = naming::role_name(datastore.id);
    let prefix = naming::cache_prefix(datastore.id);
    let password = secrets::password();

    provision::ensure_valkey_user(&settings.cache_admin_url, &user, &password, &prefix).await?;

    cluster::admit_environment(
        kube,
        &settings.data_namespace,
        datastore.id,
        &datastore.namespace,
    )
    .await?;

    let host = format!(
        "{}.{}.svc.cluster.local",
        CACHE_SERVICE, settings.data_namespace
    );
    let url = secrets::valkey_url(&user, &password, &host);
    let variable = naming::variable_name(&datastore.name, &datastore.engine);

    cluster::put_connection(kube, &datastore.namespace, &variable, &url).await?;

    // The prefix as a variable of its own, next to the URL. Every command outside it
    // is refused by the server, so an application that does not know its prefix is an
    // application whose every call fails for a reason it cannot see.
    cluster::put_connection(
        kube,
        &datastore.namespace,
        &format!("{}_PREFIX", datastore.name.to_uppercase()),
        &format!("{prefix}:"),
    )
    .await?;

    // The cache is its own cluster, named here rather than left as the Postgres one:
    // a datastore says where it lives, and this one does not live on `tenant-shared`.
    store
        .mark_available(datastore.id, CACHE_SERVICE, &prefix, &user)
        .await?;

    tracing::info!(
        datastore = %datastore.id,
        environment = %datastore.environment_id,
        name = %datastore.name,
        variable = %variable,
        "cache available"
    );

    Ok(())
}

/// Takes one away, in the order that leaves the least behind on a failure.
async fn remove(
    store: &Store,
    kube: &kube::Client,
    settings: &Settings,
    datastore: &Pending,
) -> Result<()> {
    let variable = naming::variable_name(&datastore.name, &datastore.engine);

    // The connection string first, then the path to the database, then the database.
    // Reversed, an application could hold a working connection string to a database
    // that had already been dropped, which fails in a way nobody can read.
    cluster::remove_connection(kube, &datastore.namespace, &variable).await?;
    cluster::withdraw_environment(kube, &settings.data_namespace, datastore.id).await?;

    if datastore.engine == "valkey" {
        cluster::remove_connection(
            kube,
            &datastore.namespace,
            &format!("{}_PREFIX", datastore.name.to_uppercase()),
        )
        .await?;

        if !datastore.role_name.is_empty() {
            provision::drop_valkey_user(
                &settings.cache_admin_url,
                &datastore.role_name,
                &datastore.database_name,
            )
            .await?;
        }

        store.mark_deleted(datastore.id).await?;

        tracing::info!(
            datastore = %datastore.id,
            environment = %datastore.environment_id,
            "cache removed"
        );

        return Ok(());
    }

    if !datastore.database_name.is_empty() {
        let (admin, connection) =
            tokio_postgres::connect(&settings.admin_url, tokio_postgres::NoTls)
                .await
                .context("connecting to the shared cluster as administrator")?;

        let handle = tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::debug!(%error, "administrative connection closed");
            }
        });

        provision::drop_postgres(&admin, &datastore.database_name, &datastore.role_name).await?;
        handle.abort();
    }

    store.mark_deleted(datastore.id).await?;

    tracing::info!(
        datastore = %datastore.id,
        environment = %datastore.environment_id,
        "datastore removed"
    );

    Ok(())
}
