//! The release step's work, as a library so it can be tested against real Postgres
//! (`workers/billing-db-tests`). What the release step is for is described in the
//! binary.

pub mod metrics;
pub mod store;

use anyhow::Result;
use chrono::Utc;
use store::{Awaiting, CheckData, CheckFailure, FailureKind, Previous, Promoted, Store, Variables};

/// The longest a check waits for its data. Longer than one copy may take, because it may
/// have to wait for others. Past this, the steward is not running or cannot finish.
const DATA_DEADLINE: chrono::Duration = chrono::Duration::minutes(45);

/// Releases every deployment whose image is ready.
pub async fn promote_ready(
    store: &mut Store,
    region: &str,
    gauges: &metrics::Metrics,
) -> Result<()> {
    for work in store.promotable(region).await? {
        match store.promote(&work).await {
            Ok(Some(promoted)) => {
                let Promoted {
                    revision_id,
                    version,
                    checking,
                } = promoted;
                tracing::info!(
                    deployment = %work.deployment_id,
                    revision = %revision_id,
                    version,
                    checking,
                    "promoted"
                );
                gauges.promotions.increment();
                let message = if checking {
                    format!(
                        "Built as revision {version}. Checking that it starts before switching to it."
                    )
                } else {
                    format!("Released as revision {version}. Starting it up.")
                };
                store
                    .log(work.workspace_id, work.deployment_id, &message)
                    .await?;
            }
            Ok(None) => {
                tracing::info!(deployment = %work.deployment_id, "cancelled before it was released");
            }
            Err(error) => {
                // Left in `releasing` rather than failed: the artifact exists and the
                // next pass can try again. Failing a deployment whose image is
                // perfectly good would throw away a build somebody paid for.
                tracing::error!(deployment = %work.deployment_id, "could not promote: {error:#}");
            }
        }
    }

    Ok(())
}

/// Marks released deployments live once they serve, and takes back those that do not.
pub async fn confirm_or_roll_back(
    store: &mut Store,
    region: &str,
    deadline: chrono::Duration,
    gauges: &metrics::Metrics,
) -> Result<()> {
    let waiting = store.awaiting(region).await?;
    gauges.awaiting_readiness.set(waiting.len() as u64);

    for work in waiting {
        if !work.switched {
            check(store, &work, deadline).await?;
            continue;
        }

        if is_serving(&work) {
            store.mark_live(work.deployment_id).await?;
            store
                .log(
                    work.workspace_id,
                    work.deployment_id,
                    &format!("Revision {} is serving.", work.revision_version),
                )
                .await?;
            gauges.confirmations.increment();
            tracing::info!(deployment = %work.deployment_id, "live");
            continue;
        }

        // Somebody else moved the environment on — a newer deploy, or a rollback by
        // hand. This deployment is no longer what production is meant to be, and
        // rolling anything back on its behalf would undo their decision.
        if work.active_revision_id != Some(work.revision_id) {
            store
                .log(
                    work.workspace_id,
                    work.deployment_id,
                    "Superseded by a newer release.",
                )
                .await?;
            store
                .fail_in_place(
                    work.deployment_id,
                    FailureKind::Superseded,
                    "Superseded by a newer release.",
                )
                .await?;
            continue;
        }

        if Utc::now() - work.promoted_at < deadline {
            continue;
        }

        // What Kubernetes said, when it said anything. "Did not become ready" on its own
        // tells a developer only that something is wrong.
        let cause = store
            .failure_detail(work.revision_id)
            .await?
            .unwrap_or_else(|| format!("not ready within {} seconds", deadline.num_seconds()));

        // Never moved again. The customer chose this revision, often to get away from
        // another, and any we picked could be worse. Or the release step did, to take
        // back a deploy, and its only other choice is variables that were replaced. It
        // passed its check, so it can start. Nothing needs to move to keep the
        // site up: Kubernetes keeps what was serving until the new pods are ready, and
        // keeps trying to start them.
        if work.is_rollback {
            // Said first: the customer may have rolled back because of a fault in the
            // very revision their visitors are still getting.
            let serving = store
                .still_serving(&work)
                .await?
                .map_or_else(String::new, |version| {
                    format!(" Revision {version} is still serving.")
                });
            let advice = advice(store, &work).await?;
            // The advice before the cause: a long cause is cut short, and the advice
            // must not be.
            let reason = format!(
                "Revision {version} has not started.{serving} The environment is still \
                 set to revision {version} and will use it if it starts. {advice} \
                 Cause: {cause}",
                version = work.revision_version,
            );
            store
                .fail_in_place(work.deployment_id, FailureKind::Starting, &reason)
                .await?;
            store
                .log(work.workspace_id, work.deployment_id, &reason)
                .await?;
            tracing::warn!(deployment = %work.deployment_id, "a rollback did not start; left in place");
            continue;
        }

        // Moved on since it was listed. The next pass closes it as superseded.
        let Some((returned, reason)) = store.take_back(&work, &cause).await? else {
            continue;
        };
        store
            .log(work.workspace_id, work.deployment_id, &reason)
            .await?;

        tracing::warn!(deployment = %work.deployment_id, ?returned, "rolled back");
    }

    Ok(())
}

/// Switches to a release that has passed its check, or fails one that cannot.
async fn check(store: &mut Store, work: &Awaiting, deadline: chrono::Duration) -> Result<()> {
    // Another release, or a rollback by hand, is being checked instead.
    if work.checking_deployment_id != Some(work.deployment_id) {
        let reason = "Superseded by a newer release.";
        store
            .log(work.workspace_id, work.deployment_id, reason)
            .await?;
        return store
            .fail_in_place(work.deployment_id, FailureKind::Superseded, reason)
            .await;
    }

    let mut failure = CheckFailure::DidNotStart;
    let cause = if work.environment_status == "suspended" {
        // Its pods are stopped, so it can neither pass nor be given longer.
        failure = CheckFailure::Suspended;
        "the environment was suspended before this could be checked".to_owned()
    } else if let CheckData::Failed { reason, refused } = &work.data {
        failure = CheckFailure::NeverRan { refused: *refused };
        reason.clone()
    } else if work.data == CheckData::Waiting {
        // Even with a pod ready: that one is not using the data it should.
        if Utc::now() - work.promoted_at < DATA_DEADLINE {
            return Ok(());
        }
        failure = CheckFailure::NeverRan { refused: false };
        format!(
            "Ryokai did not finish copying its databases within {} minutes",
            DATA_DEADLINE.num_minutes()
        )
    } else if let Previous::Trying {
        revision_id,
        version,
        works,
    } = work.previous
    {
        if works {
            return switch(store, work).await;
        }
        if Utc::now() - work.promoted_at < deadline {
            return Ok(());
        }
        failure = CheckFailure::BreaksPrevious(version);
        store
            .previous_failure_detail(work, revision_id)
            .await?
            .unwrap_or_else(|| {
                format!("it was not ready within {} seconds", deadline.num_seconds())
            })
    } else if work.passed && work.previous == Previous::Needed {
        if store.try_previous(work).await? {
            store
                .log(
                    work.workspace_id,
                    work.deployment_id,
                    &format!(
                        "Revision {} started. Checking that the version that is live still works on the data it changed.",
                        work.revision_version
                    ),
                )
                .await?;
        }
        return Ok(());
    } else if work.passed {
        return switch(store, work).await;
    } else if Utc::now() - work.promoted_at < deadline {
        return Ok(());
    } else {
        store
            .failure_detail(work.revision_id)
            .await?
            .unwrap_or_else(|| not_ready(work, deadline))
    };

    let advice = match failure {
        CheckFailure::DidNotStart if work.is_rollback => {
            format!(" {}", advice(store, work).await?)
        }
        CheckFailure::BreaksPrevious(_) => {
            " A rollback might not work either. Make the change in steps that both \
             versions work with, or choose Release anyway."
                .to_owned()
        }
        CheckFailure::DidNotStart | CheckFailure::NeverRan { .. } | CheckFailure::Suspended => {
            String::new()
        }
    };
    if let Some(reason) = store.fail_check(work, failure, &advice, &cause).await? {
        store
            .log(work.workspace_id, work.deployment_id, &reason)
            .await?;
        tracing::warn!(deployment = %work.deployment_id, "did not pass its check");
    }
    Ok(())
}

/// Switches to a release that passed its check.
async fn switch(store: &mut Store, work: &Awaiting) -> Result<()> {
    // Not if that has changed since it was listed. The next pass sees what to.
    if store.switch(work).await? {
        store
            .log(
                work.workspace_id,
                work.deployment_id,
                &format!(
                    "Revision {} started. Switching to it.",
                    work.revision_version
                ),
            )
            .await?;
        tracing::info!(deployment = %work.deployment_id, "passed its check");
    }
    Ok(())
}

/// Why a check that Kubernetes says nothing about did not pass.
///
/// Both are possible with a release check page, and Kubernetes does not say which: the
/// page is only asked for once the app has started.
fn not_ready(work: &Awaiting, deadline: chrono::Duration) -> String {
    let seconds = deadline.num_seconds();
    if work.release_check_path.is_empty() {
        format!("not ready within {seconds} seconds")
    } else {
        format!(
            "it did not start, or its release check page ({}) did not succeed, within {seconds} seconds",
            work.release_check_path
        )
    }
}

/// What a customer can do about a rollback that did not start.
async fn advice(store: &Store, work: &Awaiting) -> Result<&'static str> {
    Ok(match store.variables(work).await? {
        Variables::Old => {
            "It has old variables, so a password may be out of date: try again with \
             the current ones, deploy, or roll back to another revision."
        }
        Variables::Changed => {
            "If your current variables are the problem, change them and try again, \
             or roll back with the old ones. You can also deploy."
        }
        Variables::NeverChanged => "You can try again, deploy, or roll back to another revision.",
    })
}

/// Whether this deployment's revision is the one serving.
///
/// Both halves matter: the controller reporting the environment running, and the
/// environment still pointing at *this* revision. Running alone would call a
/// deployment live when a newer one had already replaced it.
fn is_serving(work: &Awaiting) -> bool {
    work.environment_status == "running" && work.active_revision_id == Some(work.revision_id)
}
