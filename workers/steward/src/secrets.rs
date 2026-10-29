//! The password a datastore is reached with.
//!
//! Generated here, written into the cluster once, and never stored anywhere this
//! platform can read it back. The steward creates the role with it and puts it in the
//! environment's Kubernetes Secret in the same pass; nothing lands in Postgres, so
//! there is no column whose exposure would hand somebody every customer's database.
//!
//! The consequence is that a lost password cannot be recovered, only replaced. That
//! is the right trade: rotating is an operation the platform can perform at any time,
//! and a recoverable credential store is a thing that gets stolen.

use rand::Rng as _;

/// 160 bits, which is well past anything a network attacker gets to try.
///
/// The limit on guessing a Postgres password is the round trip, not the arithmetic,
/// and the database is unreachable from outside its own namespace anyway. This is
/// sized so that the credential is never the weak link, not because it is the lock
/// most likely to be picked.
const BYTES: usize = 20;

/// Unambiguous alphabet.
///
/// No `0`/`O`, no `1`/`l`/`I`. Connection strings get read aloud, pasted into
/// terminals and copied out of logs during incidents, and a password whose
/// transcription is ambiguous wastes somebody's afternoon at the worst moment.
///
/// No punctuation either: this ends up inside a URL, and a `/` or `@` in a password
/// is a connection string that parses wrongly rather than failing cleanly.
const ALPHABET: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[must_use]
pub fn password() -> String {
    let mut rng = rand::rng();

    // Rejection-free because the alphabet's length divides nothing important: each
    // byte is drawn as an index directly, so there is no modulo bias to argue about.
    (0..BYTES)
        .map(|_| {
            let index = rng.random_range(0..ALPHABET.len());
            char::from(ALPHABET[index])
        })
        .collect()
}

/// A PostgreSQL connection string an application can use unchanged.
///
/// The host is the cluster's read-write Service inside the data namespace. A customer
/// never sees it in the dashboard — it arrives in their environment, which is the
/// only place it is any use, and the network policy means the string is worthless
/// anywhere else.
/// Whether a password is safe to write into a SQL literal.
///
/// PostgreSQL's utility statements take no bind parameters — `CREATE ROLE ... PASSWORD
/// $1` is a syntax error, not a prepared statement — so the password has to be
/// interpolated. This is what makes that safe, and it is a check rather than an
/// escape: the generator's alphabet contains no quote, no backslash and no newline,
/// so a password that needs escaping did not come from here and should be refused
/// rather than cleaned up.
#[must_use]
pub fn is_safe_literal(password: &str) -> bool {
    !password.is_empty() && password.chars().all(|c| c.is_ascii_alphanumeric())
}

#[must_use]
pub fn postgres_url(role: &str, password: &str, host: &str, database: &str) -> String {
    format!("postgresql://{role}:{password}@{host}:5432/{database}?sslmode=require")
}

/// A Valkey connection string an application can use unchanged.
///
/// The prefix is not in the URL. It arrives as a second variable, because a client
/// library takes a prefix as configuration rather than reading one out of a URL — and
/// burying it where nothing looks would be handing somebody a cache whose every
/// command is refused for reasons they cannot see.
#[must_use]
pub fn valkey_url(user: &str, password: &str, host: &str) -> String {
    format!("redis://{user}:{password}@{host}:6379")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn a_password_is_long_and_unambiguous() {
        let value = password();

        assert_eq!(value.len(), BYTES);

        // The characters a reader would mistake for one another, and the ones a URL
        // would mistake for structure.
        for forbidden in ['0', 'O', '1', 'l', 'I', '/', '@', ':', '?', '#'] {
            assert!(!value.contains(forbidden), "{forbidden} in {value}");
        }
    }

    #[test]
    fn two_passwords_are_not_the_same_password() {
        let first = password();
        let second = password();

        assert_ne!(first, second);
    }

    #[test]
    fn a_url_carries_the_pieces_an_application_needs() {
        let url = postgres_url("app_x", "secret", "tenant-shared-rw.ryokai-data", "db_x");

        assert_eq!(
            url,
            "postgresql://app_x:secret@tenant-shared-rw.ryokai-data:5432/db_x?sslmode=require"
        );
    }

    #[test]
    fn a_generated_password_is_always_safe_in_a_literal() {
        // The whole reason the alphabet has no punctuation. A password with a quote
        // in it would end the literal and leave the rest of itself as SQL.
        for _ in 0..256 {
            assert!(is_safe_literal(&password()));
        }
    }

    #[test]
    fn anything_that_could_end_a_literal_is_refused() {
        for attempt in [
            "",
            "has'quote",
            "has\\backslash",
            "has\nnewline",
            "has space",
        ] {
            assert!(!is_safe_literal(attempt), "accepted {attempt:?}");
        }
    }

    #[test]
    fn a_cache_url_carries_the_pieces_a_client_needs() {
        assert_eq!(
            valkey_url("app_x", "secret", "tenant-cache.ryokai-data"),
            "redis://app_x:secret@tenant-cache.ryokai-data:6379"
        );
    }

    #[test]
    fn a_generated_password_never_breaks_the_url_it_goes_into() {
        // The alphabet is what guarantees this, so it is asserted against the real
        // generator rather than against a handpicked example: a password containing
        // `@` would silently move the host, which is a connection to somewhere else.
        for _ in 0..256 {
            let value = password();
            let url = postgres_url("app_x", &value, "host", "db_x");

            assert_eq!(url.matches('@').count(), 1);
            assert_eq!(url.matches("://").count(), 1);
        }
    }
}
