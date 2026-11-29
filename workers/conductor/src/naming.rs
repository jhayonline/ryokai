//! Names the controller derives, and the rules they have to satisfy.
//!
//! Every value here ends up in a Kubernetes object name, a DNS label, or both, so the
//! constraints are not ours: 63 characters, lowercase alphanumerics and hyphens, no
//! hyphen at either end. Deriving them in one place with tests means a customer
//! calling their project something long or unusual cannot produce an object the API
//! server rejects at deploy time.

use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Longest a single DNS label may be.
const MAX_LABEL: usize = 63;

/// How much of each human-readable part survives into a hostname.
const PART: usize = 16;

/// Hex characters of environment-id digest appended to a hostname.
const DIGEST: usize = 6;

pub use ryokai_shared::naming::{DATASTORE_SECRET, check_datastore_secret};

/// The Ingress carrying the names that redirect to the canonical one.
pub const REDIRECT_INGRESS: &str = "web-redirect";

/// The Traefik middleware that performs that redirect.
pub const REDIRECT_MIDDLEWARE: &str = "canonical-redirect";

/// The Secret cert-manager puts a custom hostname's certificate in.
///
/// One per hostname rather than one for all of an environment's names. They are
/// issued independently — each waits on the customer's own DNS reaching the
/// authority — and sharing a Secret would make one slow name hold up every other.
///
/// The hostname is hashed rather than used directly: a Secret name is a DNS label and
/// a hostname is longer than one, and dots are not allowed in the middle of names
/// Kubernetes will accept here.
#[must_use]
pub fn certificate_secret(hostname: &str) -> String {
    let digest = Sha256::digest(hostname.as_bytes());

    let hex: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();

    format!("cert-{hex}")
}

/// The namespace an environment's objects live in.
///
/// Re-exported from `ryokai-shared` rather than derived here. The steward writes into
/// this namespace too, and a format string in both places is one that drifts — the
/// failure being a network policy admitting a namespace nobody runs in, which is
/// accepted by the API server and simply does not work.
pub use ryokai_shared::naming::environment_namespace as namespace;

/// The hostname an environment is served on.
///
/// Readable, and bounded. The documented shape is
/// `<environment>-<project>-<workspace>`, but three slugs of up to forty characters
/// is twice what a DNS label allows, so each part is truncated and a short digest of
/// the environment id is appended. The digest is what keeps two workspaces whose
/// slugs share a prefix from colliding on one hostname.
#[must_use]
pub fn hostname(
    environment: &str,
    project: &str,
    workspace: &str,
    environment_id: Uuid,
    base_domain: &str,
) -> String {
    let digest = short_digest(environment_id);

    let label = format!(
        "{}-{}-{}-{}",
        clamp(environment, PART),
        clamp(project, PART),
        clamp(workspace, PART),
        digest
    );

    debug_assert!(label.len() <= MAX_LABEL, "hostname label too long: {label}");

    format!("{label}.{base_domain}")
}

/// Six hex characters of the environment id's digest.
///
/// Of the id rather than of the slugs: the slugs can change, and a hostname that moves
/// when somebody renames their project breaks every DNS record pointed at it.
fn short_digest(environment_id: Uuid) -> String {
    let digest = Sha256::digest(environment_id.as_bytes());
    digest
        .iter()
        .take(DIGEST / 2 + 1)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        .chars()
        .take(DIGEST)
        .collect()
}

/// Truncates to a DNS-safe label fragment, never leaving a hyphen at the cut.
fn clamp(value: &str, max: usize) -> String {
    let sanitised: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                c
            } else if c.is_ascii_uppercase() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();

    let trimmed = sanitised
        .get(..max.min(sanitised.len()))
        .unwrap_or(&sanitised)
        .trim_matches('-')
        .to_owned();

    // A part that sanitised away entirely still needs to contribute something, or two
    // environments differing only in that part would produce the same label.
    if trimmed.is_empty() {
        "x".to_owned()
    } else {
        trimmed
    }
}

/// Name of the Deployment for one process type. Scoped by namespace, so the bare
/// process name is unambiguous and readable in `kubectl get`.
#[must_use]
pub fn deployment(process_type: &str) -> String {
    process_type.to_owned()
}

/// The Service in front of the web process.
pub const SERVICE: &str = "web";

/// The Deployment of a release's check, and the process label of its pod.
///
/// Not `web`, which is what the Service sends traffic to, what the sleeper scales, and
/// what the environment's own Deployment adopts pods by.
pub const CHECK: &str = "web-check";

/// The Secret that held an environment's variables when every revision shared one.
///
/// Still used by pods released before each set had its own; see
/// [`crate::objects::variables_secret`].
pub const SHARED_SECRET: &str = "env-vars";

/// The Secret holding one set of variables, which never changes.
#[must_use]
pub fn variables_secret(variables: Uuid) -> String {
    format!("{SHARED_SECRET}-{variables}")
}

/// The Secret holding the variables of a check's copy, which are not quite those of the
/// revision it runs.
///
/// One for each deployment and revision, so that no copy ever reads another's. Named
/// like any set of variables, so it is removed like one.
#[must_use]
pub fn check_variables_secret(deployment: Uuid, revision: Uuid) -> String {
    let digest = Sha256::new()
        .chain_update(deployment)
        .chain_update(revision)
        .finalize();
    let mut id = [0; 16];
    id.copy_from_slice(&digest[..16]);
    variables_secret(Uuid::from_bytes(id))
}

/// Whether a Secret holds variables, as opposed to a certificate or a datastore's
/// connection string.
#[must_use]
pub fn is_variables_secret(name: &str) -> bool {
    name == SHARED_SECRET
        || name
            .strip_prefix(SHARED_SECRET)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|id| Uuid::parse_str(id).is_ok())
}

/// The Ingress routing the environment's hostname.
pub const INGRESS: &str = "web";

/// The stand-in for the sleeper's interceptor, inside the tenant namespace.
///
/// An Ingress can only name a Service in its own namespace, and the interceptor lives
/// in the platform's. This is an ExternalName pointing at it, which is the smallest
/// thing that bridges the two without copying the interceptor into every tenant.
pub const INTERCEPTOR: &str = "web-sleeper";

/// The object that tells the sleeper which Deployment a host belongs to.
pub const SCALED_OBJECT: &str = "web";

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    const ID: &str = "3f2b1c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

    fn id() -> Uuid {
        Uuid::parse_str(ID).expect("fixture uuid")
    }

    fn is_dns_label(label: &str) -> bool {
        !label.is_empty()
            && label.len() <= MAX_LABEL
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    }

    #[test]
    fn a_certificate_secret_is_a_legal_name_and_unique_per_hostname() {
        let a = certificate_secret("shop.example.com");
        let b = certificate_secret("www.example.com");

        assert_ne!(a, b);

        // A Secret name is a DNS label: no dots, no uppercase, inside 253 characters
        // and comfortably inside the 63 a label allows. The hostname goes through a
        // digest precisely because it satisfies none of that itself.
        for name in [&a, &b] {
            assert!(name.len() <= 63, "{name} is too long");
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            );
        }
    }

    #[test]
    fn a_certificate_secret_is_stable() {
        // Written into the Ingress and read by cert-manager. A name that moved
        // between passes would reissue a certificate on every reconcile, which is a
        // fast way to meet a certificate authority's rate limit.
        assert_eq!(
            certificate_secret("shop.example.com"),
            certificate_secret("shop.example.com")
        );
    }

    #[test]
    fn namespace_is_derived_from_the_id_not_the_name() {
        let ns = namespace(id());
        assert_eq!(ns, format!("ryokai-env-{ID}"));
        assert!(ns.len() <= MAX_LABEL);
        assert!(is_dns_label(&ns));
    }

    #[test]
    fn hostname_is_readable() {
        let host = hostname("production", "checkout", "ama-studio", id(), "ryokai.test");
        assert!(host.starts_with("production-checkout-ama-studio-"));
        assert!(host.ends_with(".ryokai.test"));
    }

    #[test]
    fn hostname_fits_a_dns_label_however_long_the_slugs_are() {
        let host = hostname(
            &"e".repeat(40),
            &"p".repeat(40),
            &"w".repeat(40),
            id(),
            "ryokai.test",
        );

        let label = host.split('.').next().expect("a label");
        assert!(is_dns_label(label), "not a valid label: {label}");
    }

    #[test]
    fn hostname_distinguishes_environments_that_truncate_the_same() {
        let other = Uuid::parse_str("11111111-2222-4333-8444-555555555555").expect("fixture");

        let a = hostname(
            &"same".repeat(8),
            "project",
            "workspace",
            id(),
            "ryokai.test",
        );
        let b = hostname(
            &"same".repeat(8),
            "project",
            "workspace",
            other,
            "ryokai.test",
        );

        assert_ne!(a, b, "two environments collided on one hostname");
    }

    #[test]
    fn hostname_is_stable_for_the_same_environment() {
        assert_eq!(
            hostname("production", "checkout", "ama", id(), "ryokai.test"),
            hostname("production", "checkout", "ama", id(), "ryokai.test")
        );
    }

    #[test]
    fn hostname_survives_names_that_are_not_dns_safe() {
        let host = hostname(
            "Prod/Env",
            "Ama's Checkout",
            "Kofi & Co.",
            id(),
            "ryokai.test",
        );
        let label = host.split('.').next().expect("a label");

        assert!(is_dns_label(label), "not a valid label: {label}");
    }

    #[test]
    fn hostname_handles_a_part_with_nothing_dns_safe_in_it() {
        // An all-emoji project name sanitises to nothing. It still has to contribute
        // a fragment, or two projects differing only there would share a hostname.
        let host = hostname("production", "🎧🎧🎧", "ama", id(), "ryokai.test");
        let label = host.split('.').next().expect("a label");

        assert!(is_dns_label(label), "not a valid label: {label}");
        assert!(
            label.contains("-x-"),
            "the empty part contributed nothing: {label}"
        );
    }

    #[test]
    fn digest_is_six_hex_characters() {
        let digest = short_digest(id());
        assert_eq!(digest.len(), DIGEST);
        assert!(digest.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
