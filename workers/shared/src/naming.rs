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
