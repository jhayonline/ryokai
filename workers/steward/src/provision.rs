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
