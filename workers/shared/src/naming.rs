//! Names more than one worker has to agree on.
//!
//! Only the ones that genuinely cross a component boundary live here. A name derived
//! in two places is a name that drifts, and the failure is quiet: the steward writes
//! a network policy admitting a namespace nobody runs in, the policy is accepted, and
//! an application cannot reach its database for reasons that look like nothing.
//!
//! Everything a single worker derives for itself stays in that worker.

use uuid::Uuid;

/// The namespace an environment's objects live in.
///
/// Derived from the id rather than the name, so renaming an environment is not a
/// migration of every object inside it.
///
/// The controller creates it; the steward writes a Secret into it and admits it to
/// the data namespace. Those are different processes reaching the same place, which
/// is the whole reason this is not a `format!` in each of them.
#[must_use]
pub fn environment_namespace(environment_id: Uuid) -> String {
    format!("ryokai-env-{environment_id}")
}

/// The Secret a datastore's connection string arrives in.
///
/// The steward writes it; the controller mounts it. The same crossing as the
/// namespace above, and the same reason to have one definition: a constant spelled
/// twice is one that can be respelled once.
///
/// Kept apart from the customer's own variables because the two have different owners
/// and different lifetimes. Adding a database must not rewrite a secret bundle, and
/// rolling back to an earlier bundle must not take away the database the application
/// is currently using.
pub const DATASTORE_SECRET: &str = "ryokai-datastores";

/// The Secret a release's check gets its connection strings from, in place of
/// [`DATASTORE_SECRET`].
///
/// One for each deployment, so that a check can never read what another was given.
#[must_use]
pub fn check_datastore_secret(deployment_id: Uuid) -> String {
    format!("ryokai-check-datastores-{deployment_id}")
}

/// The environment variable a datastore's connection string arrives as.
///
/// `MAIN_DATABASE_URL` for a datastore called `main`. Uppercased with the engine's
/// own suffix, because `DATABASE_URL` is what a framework looks for and a customer
/// should be able to name one `main` and have it land somewhere recognisable.
#[must_use]
pub fn datastore_variable(datastore_name: &str, engine: &str) -> String {
    let suffix = match engine {
        "valkey" => "REDIS_URL",
        _ => "DATABASE_URL",
    };

    format!("{}_{suffix}", datastore_name.to_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_namespace_is_a_legal_dns_label() {
        let name = environment_namespace(Uuid::new_v4());

        // 63 characters is the limit, and `ryokai-env-` plus a hyphenated uuid is 47.
        assert!(name.len() <= 63, "{name} is too long");
        assert!(name.starts_with(|c: char| c.is_ascii_lowercase()));
        assert!(
            name.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
        assert!(!name.ends_with('-'));
    }
}
