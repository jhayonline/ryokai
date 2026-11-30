//! What a customer's database and role are actually called.
//!
//! Generated from the datastore's id rather than from the name the customer chose.
//! Two reasons, and the second is the important one.
//!
//! A chosen name collides. Every workspace that calls its database `app` would want
//! the same identifier on a shared cluster, and the first one there would win.
//!
//! A chosen name is also a channel. Postgres identifiers appear in error messages, in
//! `pg_stat_activity`, and in the log lines this cluster writes for every slow query —
//! so a name a customer controls is a string a customer controls in places other
//! customers' output passes through. A uuid in hex is not.

use uuid::Uuid;

/// The Service the shared cache answers on, and what a cache datastore records as the
/// cluster it lives on.
pub const CACHE_SERVICE: &str = "tenant-cache";

/// Postgres truncates identifiers at 63 bytes and does it silently, which would turn
/// two distinct datastores into one name. Everything here is built well inside it.
const MAX_IDENTIFIER: usize = 63;

/// The database a datastore's data lives in.
#[must_use]
pub fn database_name(datastore_id: Uuid) -> String {
    format!("db_{}", datastore_id.simple())
}

/// The role the owning environment connects as.
///
/// One role per datastore, not one per workspace. A workspace with two databases
/// should not have a single credential that opens both: leaking the connection string
/// from one application is then one database to rotate rather than all of them.
#[must_use]
pub fn role_name(datastore_id: Uuid) -> String {
    format!("app_{}", datastore_id.simple())
}

/// The Kubernetes NetworkPolicy admitting one environment to the data namespace.
#[must_use]
pub fn policy_name(datastore_id: Uuid) -> String {
    format!("datastore-{}", datastore_id.simple())
}

/// The Secret, in the environment's own namespace, holding its connection strings.
///
/// One Secret for every datastore an environment has rather than one each: the
/// container mounts it with `envFrom`, and a list of secret references that grows
/// with the number of databases is a pod spec that changes every time one is added.
///
/// Shared with the controller, which mounts it. Two spellings of one name is a name
/// that drifts, and the failure is an application that cannot see its database for
/// reasons nothing reports.
pub use ryokai_shared::naming::DATASTORE_SECRET as CONNECTION_SECRET;

pub use ryokai_shared::naming::datastore_variable as variable_name;

/// The key prefix a cache datastore is confined to.
///
/// The same hex as the database name, because the reasoning is the same: a prefix the
/// customer chose would collide on a shared instance, and a prefix that appears in
/// another tenant's error output is a string a customer controls where it does not
/// belong.
#[must_use]
pub fn cache_prefix(datastore_id: Uuid) -> String {
    format!("c_{}", datastore_id.simple())
}

/// What everything made for one release's check starts with.
///
/// Nothing else does: a customer's own databases and roles are `db_` and `app_`. That
/// is what makes it safe to delete by.
#[must_use]
pub fn check_prefix(deployment_id: Uuid) -> String {
    format!("chk_{}_", deployment_id.simple())
}

/// A check's own copy of a datastore: its database, its role, and for a cache its user
/// and key prefix.
///
/// Part of the datastore's id, because all of both would be longer than a name can be.
/// It only has to tell one environment's datastores apart.
#[must_use]
pub fn check_copy(deployment_id: Uuid, datastore_id: Uuid) -> String {
    let datastore = datastore_id.simple().to_string();
    format!("{}{}", check_prefix(deployment_id), &datastore[..20])
}

/// The role that reads the real database while it is copied, and is then dropped.
#[must_use]
pub fn check_reader(copy: &str) -> String {
    format!("{copy}_r")
}

/// The Job that makes a copy. Object names cannot have underscores.
#[must_use]
pub fn check_job(copy: &str) -> String {
    copy.replace('_', "-")
}

/// The role that reads a recovered database during a restore. It exists only on the
/// recovered cluster, and goes with it.
#[must_use]
pub fn restore_reader(restore_id: Uuid) -> String {
    format!("rst_{}_r", restore_id.simple())
}

/// The role that writes a restored database, until the restore ends.
#[must_use]
pub fn restore_writer(restore_id: Uuid) -> String {
    format!("rst_{}_w", restore_id.simple())
}

/// The Secret, in the data namespace, with the passwords of a restore's two roles.
#[must_use]
pub fn restore_passwords(restore_id: Uuid) -> String {
    format!("restore-logins-{restore_id}")
}

/// The Secret, in the data namespace, with the passwords of a check's copies.
#[must_use]
pub fn check_passwords(deployment_id: Uuid) -> String {
    format!("release-check-{deployment_id}")
}

/// Whether an identifier is safe to interpolate into DDL.
///
/// Postgres has no bind parameters for identifiers, so the names above are
/// interpolated as text and this is what stands between that and an injection. It is
/// deliberately stricter than Postgres allows: the names this module generates are
/// the only ones it should ever see, and anything else is a bug worth refusing rather
/// than quoting around.
#[must_use]
pub fn is_safe_identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_IDENTIFIER
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn names_are_derived_from_the_id_and_fit() {
        let id = Uuid::parse_str("e2000000-4444-4000-8000-000000000001").expect("a uuid");

        assert_eq!(database_name(id), "db_e2000000444440008000000000000001");
        assert_eq!(role_name(id), "app_e2000000444440008000000000000001");

        // 3 + 32 is a long way inside 63, and staying inside it is what stops two
        // datastores silently becoming one database.
        assert!(database_name(id).len() < MAX_IDENTIFIER);
        assert!(role_name(id).len() < MAX_IDENTIFIER);
    }

    #[test]
    fn two_datastores_never_share_a_name() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();

        assert_ne!(database_name(a), database_name(b));
        assert_ne!(role_name(a), role_name(b));

        // And a database is never a role, which would otherwise be an ownership
        // tangle waiting for the first customer to find it.
        assert_ne!(database_name(a), role_name(a));
    }

    #[test]
    fn generated_names_are_always_safe_to_interpolate() {
        for _ in 0..64 {
            let id = Uuid::new_v4();
            assert!(is_safe_identifier(&database_name(id)));
            assert!(is_safe_identifier(&role_name(id)));
        }
    }

    #[test]
    fn anything_a_customer_could_write_is_refused() {
        // The generator cannot produce these. The check exists for the day somebody
        // passes a name through from somewhere else, which is the day it matters.
        for attempt in [
            "",
            "db; DROP DATABASE postgres",
            "db\"name",
            "DB_UPPER",
            "1leading",
            "has-a-hyphen",
            "trailing ",
        ] {
            assert!(!is_safe_identifier(attempt), "accepted {attempt:?}");
        }

        let too_long = "a".repeat(MAX_IDENTIFIER + 1);
        assert!(!is_safe_identifier(&too_long));
    }

    #[test]
    fn a_cache_prefix_is_safe_and_unique() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();

        // Interpolated into an ACL rule, so it goes through the same check as every
        // other generated identifier.
        assert!(is_safe_identifier(&cache_prefix(a)));
        assert_ne!(cache_prefix(a), cache_prefix(b));

        // And never equal to the role that uses it, so a confused argument order is
        // a failure rather than a silent mis-scope.
        assert_ne!(cache_prefix(a), role_name(a));
    }

    #[test]
    fn a_variable_is_named_after_what_the_customer_called_it() {
        assert_eq!(variable_name("main", "postgres"), "MAIN_DATABASE_URL");
        assert_eq!(variable_name("sessions", "valkey"), "SESSIONS_REDIS_URL");
    }
}
