//! Creating a customer's database on the shared cluster.
//!
//! The work is four statements, and almost all of the thought is in what gets taken
//! away rather than what gets granted.
//!
//! A fresh PostgreSQL database is more open than it looks. Every role may connect to
//! it, and before PostgreSQL 15 every role could create objects in its public schema.
//! On a cluster shared between customers that is not a default to inherit — it is one
//! tenant able to open another's database and look around. So the connect privilege
//! is revoked from PUBLIC and granted back to exactly one role.

use crate::naming;
use anyhow::{Context, Result, bail};
use tokio_postgres::Client;

/// Creates the role and the database, and shuts the door behind them.
///
/// Idempotent by necessity rather than by politeness: a steward that crashes between
/// the role and the database must be able to finish the job on its next pass, and the
/// alternative is a half-made database nobody can clean up without a human.
pub async fn create_postgres(
    admin: &Client,
    database: &str,
    role: &str,
    password: &str,
) -> Result<()> {
    // Identifiers cannot be bound as parameters, so they are interpolated — and this
    // is what stands between that and an injection. The names come from `naming`,
    // which generates them from a uuid, so a failure here is a bug rather than a
    // customer, and refusing is better than quoting around it.
    if !naming::is_safe_identifier(database) || !naming::is_safe_identifier(role) {
        bail!("refusing to create objects named {database:?} / {role:?}");
    }

    // The password is interpolated, not bound. PostgreSQL's utility statements take
    // no parameters at all — `CREATE ROLE ... PASSWORD $1` is a syntax error rather
    // than a prepared statement — so this is checked instead: the generator's
    // alphabet has no quote, no backslash and no whitespace, and a password that
    // needs escaping did not come from it.
    if !crate::secrets::is_safe_literal(password) {
        bail!("refusing to write a password that would need escaping");
    }

    let exists: bool = admin
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)",
            &[&role],
        )
        .await
        .context("checking whether the role already exists")?
        .get(0);

    if exists {
        // Re-run after a crash. The password is reset rather than left alone: the one
        // this pass generated is the one about to be written into the environment's
        // Secret, and a role still holding the previous attempt's password would be a
        // database the application cannot open.
        admin
            .execute(
                &format!(
                    "ALTER ROLE {role} WITH LOGIN PASSWORD '{password}' NOSUPERUSER NOCREATEDB NOCREATEROLE"
                ),
                &[],
            )
            .await
            .context("resetting the role's password")?;
    } else {
        admin
            .execute(
                &format!(
                    "CREATE ROLE {role} WITH LOGIN PASSWORD '{password}' NOSUPERUSER NOCREATEDB NOCREATEROLE"
                ),
                &[],
            )
            .await
            .context("creating the role")?;
    }

    let database_exists: bool = admin
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)",
            &[&database],
        )
        .await
        .context("checking whether the database already exists")?
        .get(0);

    if !database_exists {
        // CREATE DATABASE cannot run inside a transaction, which is the reason this
        // whole function is a sequence of idempotent steps rather than one atomic
        // block. There is no version of this that is all-or-nothing.
        admin
            .execute(&format!("CREATE DATABASE {database} OWNER {role}"), &[])
            .await
            .context("creating the database")?;
    }

    // The part that matters. Without it every role on the cluster — which is to say
    // every other customer — can connect to this database.
    admin
        .execute(
            &format!("REVOKE ALL ON DATABASE {database} FROM PUBLIC"),
            &[],
        )
        .await
        .context("closing the database to everyone else")?;

    admin
        .execute(&format!("GRANT ALL ON DATABASE {database} TO {role}"), &[])
        .await
        .context("granting the owner its own database")?;

    Ok(())
}

/// Shuts the public schema inside the database the owner has just been given.
///
/// Run as a connection to that database rather than to the cluster, because schema
/// privileges live inside it. Separate from the function above for the same reason,
/// and not because the two steps are independent: a database whose public schema is
/// still open to PUBLIC is only half closed.
pub async fn harden_postgres(inside: &Client, role: &str) -> Result<()> {
    if !naming::is_safe_identifier(role) {
        bail!("refusing to grant to a role named {role:?}");
    }

    // PostgreSQL 15 and later already revoke this on a new database. Done anyway: the
    // cluster's major version is a thing that changes, and a hardening step that
    // depends on the default is one that silently stops applying after an upgrade.
    inside
        .execute("REVOKE ALL ON SCHEMA public FROM PUBLIC", &[])
        .await
        .context("closing the public schema")?;

    inside
        .execute(&format!("ALTER SCHEMA public OWNER TO {role}"), &[])
        .await
        .context("handing the public schema to the owner")?;

    Ok(())
}

/// Creates or re-asserts one customer's user on the shared cache.
///
/// Valkey has nothing like a PostgreSQL database to put a wall between two tenants,
/// so the wall is a user confined to a key prefix. `~prefix:*` is enforced by the
/// server: a command touching a key outside it is refused, not merely discouraged.
///
/// `-@dangerous` is the other half. It takes away `FLUSHALL`, `CONFIG`, `SHUTDOWN`
/// and the rest — commands whose blast radius is the whole instance rather than the
/// caller's own keys, which on a shared cache means everybody else's data.
///
/// Called on every pass rather than once. ACL users set at runtime are lost when the
/// server restarts, and a cache that forgets its users is a fleet of applications
/// that cannot authenticate. Re-asserting costs one command and removes the need for
/// an ACL file on a volume.
pub async fn ensure_valkey_user(
    admin_url: &str,
    user: &str,
    password: &str,
    prefix: &str,
) -> Result<()> {
    if !naming::is_safe_identifier(user) || !naming::is_safe_identifier(prefix) {
        bail!("refusing to create a cache user named {user:?} on {prefix:?}");
    }

    if !crate::secrets::is_safe_literal(password) {
        bail!("refusing to write a cache password that would need escaping");
    }

    let client = redis::Client::open(admin_url).context("opening the shared cache")?;

    let mut connection = client
        .get_multiplexed_async_connection()
        .await
        .context("connecting to the shared cache")?;

    redis::cmd("ACL")
        .arg("SETUSER")
        .arg(user)
        .arg("reset")
        .arg("on")
        .arg(format!(">{password}"))
        .arg(format!("~{prefix}:*"))
        // Its own pub/sub channels, under the same prefix. Without this the user
        // cannot subscribe at all, and a queue is the second thing anybody uses a
        // cache for.
        .arg(format!("&{prefix}:*"))
        .arg("+@all")
        .arg("-@dangerous")
        .exec_async(&mut connection)
        .await
        .context("creating the cache user")?;

    Ok(())
}

/// Removes a customer's cache user and everything it had stored.
///
/// The keys go with the user. A prefix left behind would hold a departed customer's
/// data on a shared instance, and the next datastore to be handed that prefix would
/// find somebody else's cache in it.
pub async fn drop_valkey_user(admin_url: &str, user: &str, prefix: &str) -> Result<()> {
    if !naming::is_safe_identifier(user) || !naming::is_safe_identifier(prefix) {
        bail!("refusing to remove a cache user named {user:?} on {prefix:?}");
    }

    let client = redis::Client::open(admin_url).context("opening the shared cache")?;

    let mut connection = client
        .get_multiplexed_async_connection()
        .await
        .context("connecting to the shared cache")?;

    unlink(&mut connection, &format!("{prefix}:*")).await?;

    redis::cmd("ACL")
        .arg("DELUSER")
        .arg(user)
        .exec_async(&mut connection)
        .await
        .context("removing the cache user")?;

    Ok(())
}

/// Deletes every key that matches.
async fn unlink(connection: &mut redis::aio::MultiplexedConnection, pattern: &str) -> Result<()> {
    // SCAN rather than KEYS: this runs against an instance serving every customer,
    // and KEYS blocks it for the length of the keyspace.
    let mut cursor: u64 = 0;

    loop {
        let (next, keys): (u64, Vec<String>) = redis::cmd("SCAN")
            .arg(cursor)
            .arg("MATCH")
            .arg(pattern)
            .arg("COUNT")
            .arg(500)
            .query_async(&mut *connection)
            .await
            .context("finding a removed cache's keys")?;

        if !keys.is_empty() {
            redis::cmd("UNLINK")
                .arg(&keys)
                .exec_async(&mut *connection)
                .await
                .context("removing a cache's keys")?;
        }

        cursor = next;
        if cursor == 0 {
            break;
        }
    }

    Ok(())
}

/// Removes a customer's database and role.
///
/// Ordered so a failure leaves something recoverable: the database goes first, and
/// only once it is gone does the role follow. A role dropped while it still owns
/// objects fails outright, which is Postgres refusing to orphan data and exactly the
/// behaviour wanted here.
pub async fn drop_postgres(admin: &Client, database: &str, role: &str) -> Result<()> {
    if !naming::is_safe_identifier(database) || !naming::is_safe_identifier(role) {
        bail!("refusing to drop objects named {database:?} / {role:?}");
    }

    // WITH (FORCE) disconnects whatever is still attached. A deletion the customer
    // asked for should not wait indefinitely on an application nobody remembered to
    // stop, and the environment's own pods are gone by the time this runs.
    admin
        .execute(
            &format!("DROP DATABASE IF EXISTS {database} WITH (FORCE)"),
            &[],
        )
        .await
        .context("dropping the database")?;

    admin
        .execute(&format!("DROP ROLE IF EXISTS {role}"), &[])
        .await
        .context("dropping the role")?;

    Ok(())
}

/// Creates the role a database is read with while it is copied.
///
/// Not the superuser. What is being copied is whatever the customer made, functions
/// included, and those must never run with more than the customer already has. It is a
/// member of the customer's own role, so it can read what that can, and can connect to
/// that customer's database and no other. It bypasses row-level security because one
/// that did not would fail on, or leave out, rows a policy hides from their owner.
///
/// The password is set again each time, so a pass that was interrupted can be repeated.
pub async fn create_reader(
    admin: &Client,
    reader: &str,
    password: &str,
    owner: &str,
) -> Result<()> {
    create_member(admin, reader, password, owner, "BYPASSRLS").await?;
    admin
        .batch_execute(&format!(
            "ALTER ROLE {reader} SET default_transaction_read_only = on"
        ))
        .await
        .context("making the reader read-only")
}

/// Creates the role a restore writes a customer's database with.
///
/// Not the superuser, for the same reason as [`create_reader`]. The restore takes on the
/// customer's own role, so that everything in the database is theirs. A function that
/// resets that gets only this role, which can do nothing the customer cannot.
///
/// Its password stops working after a day, in case it is never removed.
pub async fn create_writer(
    admin: &Client,
    writer: &str,
    password: &str,
    owner: &str,
) -> Result<()> {
    let expires = (chrono::Utc::now() + chrono::Duration::days(1)).to_rfc3339();
    create_member(
        admin,
        writer,
        password,
        owner,
        &format!("NOBYPASSRLS VALID UNTIL '{expires}'"),
    )
    .await
}

/// Removes the role a restore wrote with.
pub async fn drop_writer(admin: &Client, writer: &str) -> Result<()> {
    retire_role(admin, writer).await
}

/// Creates a login that is a member of a customer's role, and has nothing else but
/// `attributes`. Can be repeated.
async fn create_member(
    admin: &Client,
    member: &str,
    password: &str,
    owner: &str,
    attributes: &str,
) -> Result<()> {
    if !naming::is_safe_identifier(member) || !naming::is_safe_identifier(owner) {
        bail!("refusing to create {member:?} as a member of {owner:?}");
    }
    if !crate::secrets::is_safe_literal(password) {
        bail!("refusing to write a password that would need escaping");
    }

    // A member can become the role it belongs to. So one of a superuser is as good as
    // the superuser, and no customer's role should ever be one.
    let owner_is_superuser: bool = admin
        .query_one(
            "SELECT coalesce(bool_or(rolsuper), false) FROM pg_roles WHERE rolname = $1",
            &[&owner],
        )
        .await
        .context("checking the customer's role")?
        .get(0);
    if owner_is_superuser {
        bail!("{owner} is a superuser, which no customer's role should be");
    }

    let exists: bool = admin
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)",
            &[&member],
        )
        .await
        .context("checking whether the login already exists")?
        .get(0);
    let verb = if exists { "ALTER" } else { "CREATE" };

    admin
        .batch_execute(&format!(
            "{verb} ROLE {member} WITH LOGIN PASSWORD '{password}' NOSUPERUSER NOCREATEDB \
             NOCREATEROLE NOREPLICATION {attributes}"
        ))
        .await
        .context("creating the login")?;
    admin
        .batch_execute(&format!("GRANT {owner} TO {member}"))
        .await
        .context("letting the login act for the customer")
}

/// Removes the reader once the copy is made, or is not going to be.
pub async fn drop_reader(admin: &Client, reader: &str) -> Result<()> {
    retire_role(admin, reader).await
}

/// How much disk a database takes up.
pub async fn database_size(admin: &Client, database: &str) -> Result<i64> {
    Ok(admin
        .query_one("SELECT pg_database_size($1::text::name)", &[&database])
        .await
        .context("measuring a database")?
        .get(0))
}

/// Deletes every database and role made for a check.
///
/// Found by name rather than from a list, so one left by a pass that was interrupted is
/// deleted too.
pub async fn drop_check(admin: &Client, deployment_id: uuid::Uuid) -> Result<()> {
    let prefix = naming::check_prefix(deployment_id);

    for row in admin
        .query(
            "SELECT datname::text FROM pg_database WHERE starts_with(datname::text, $1)",
            &[&prefix],
        )
        .await
        .context("finding a check's databases")?
    {
        let database: String = row.get(0);
        if !naming::is_safe_identifier(&database) {
            bail!("refusing to drop a database named {database:?}");
        }
        admin
            .batch_execute(&format!("DROP DATABASE IF EXISTS {database} WITH (FORCE)"))
            .await
            .context("dropping a check's database")?;
    }

    for row in admin
        .query(
            "SELECT rolname::text FROM pg_roles WHERE starts_with(rolname::text, $1)",
            &[&prefix],
        )
        .await
        .context("finding a check's roles")?
    {
        retire_role(admin, &row.get::<_, String>(0)).await?;
    }

    Ok(())
}

/// Drops a role, or at least makes sure nobody can use it.
///
/// Role names can be seen by every customer, and one could grant this role something in
/// their own database. Postgres then refuses to drop it. Treating that as a failure
/// would let them stop checks being cleaned up, and so stop everybody's, so a role that
/// cannot be dropped is left unable to log in.
async fn retire_role(admin: &Client, role: &str) -> Result<()> {
    if !naming::is_safe_identifier(role) {
        bail!("refusing to drop a role named {role:?}");
    }

    let exists: bool = admin
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1)",
            &[&role],
        )
        .await
        .context("checking whether a role still exists")?
        .get(0);
    if !exists {
        return Ok(());
    }

    admin
        .batch_execute(&format!("ALTER ROLE {role} NOLOGIN PASSWORD NULL"))
        .await
        .context("stopping a role from logging in")?;
    if let Err(error) = admin.batch_execute(&format!("DROP ROLE {role}")).await {
        tracing::warn!(role, %error, "could not drop a role; it can no longer log in");
    }
    Ok(())
}

/// Removes every cache user made for a check, and what they stored.
pub async fn drop_check_caches(admin_url: &str, deployment_id: uuid::Uuid) -> Result<()> {
    let prefix = naming::check_prefix(deployment_id);
    let client = redis::Client::open(admin_url).context("opening the shared cache")?;
    let mut connection = client
        .get_multiplexed_async_connection()
        .await
        .context("connecting to the shared cache")?;

    let users: Vec<String> = redis::cmd("ACL")
        .arg("USERS")
        .query_async(&mut connection)
        .await
        .context("listing the cache's users")?;

    for user in users.iter().filter(|user| user.starts_with(&prefix)) {
        // The user first. One still connected could otherwise write more after.
        redis::cmd("ACL")
            .arg("DELUSER")
            .arg(user)
            .exec_async(&mut connection)
            .await
            .context("removing a check's cache user")?;
        unlink(&mut connection, &format!("{user}:*")).await?;
    }

    Ok(())
}

/// Points an administrative connection string at a different database.
///
/// The administrator's own URL names the cluster's maintenance database; closing the
/// public schema has to happen inside the one just created. Rewriting the path is
/// enough and avoids a second credential in the environment for the same account.
pub fn swap_database(url: &str, database: &str) -> Result<String> {
    let (base, rest) = url
        .rsplit_once('/')
        .context("the administrative URL has no database path")?;

    // Query parameters live after the database name and have to survive the swap.
    let query = rest.split_once('?').map(|(_, query)| query);

    Ok(match query {
        Some(query) => format!("{base}/{database}?{query}"),
        None => format!("{base}/{database}"),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::swap_database;

    #[test]
    fn an_admin_url_can_be_pointed_at_another_database() {
        let url = "postgresql://postgres:pw@tenant-shared-rw.ryokai-data:5432/postgres";

        assert_eq!(
            swap_database(url, "db_x").expect("a url"),
            "postgresql://postgres:pw@tenant-shared-rw.ryokai-data:5432/db_x"
        );
    }

    #[test]
    fn the_parameters_survive_the_swap() {
        // Losing `sslmode` here would mean the hardening step connecting in the clear
        // while every other connection to the same cluster is encrypted.
        let url = "postgresql://postgres:pw@host:5432/postgres?sslmode=require";

        assert_eq!(
            swap_database(url, "db_x").expect("a url"),
            "postgresql://postgres:pw@host:5432/db_x?sslmode=require"
        );
    }
}
