//! Removing secrets from build output before it is stored.
//!
//! A build log is the most reliable way a credential committed by accident becomes
//! permanent: it is printed by a tool, written to a database, replayed in a browser,
//! and kept. Redacting at the point of capture means the stored log never contained
//! the secret, which is a different and much stronger claim than deleting it later.
//!
//! The patterns are deliberately specific. Over-redaction is not free — a log with its
//! useful parts blanked out is why people turn redaction off — so this matches shapes
//! that are secrets rather than anything that looks random.

// The patterns below are literals. A failure to compile one is a programming error
// that every test in this module would catch, so panicking at first use is both
// correct and the only sensible behaviour — there is no runtime input to blame.
#![allow(clippy::expect_used)]

use regex::Regex;
use std::sync::LazyLock;

/// What a redacted span is replaced with.
pub const MASK: &str = "[redacted]";

/// The patterns, as text.
///
/// Public and named because they are not only compiled here: the log pipeline that
/// ships a running application's output to object storage is Vector, a separate
/// binary configured with VRL, and it must redact the same shapes. Vector is itself
/// Rust and uses the same regex crate, so these strings are portable verbatim — and a
/// test asserts the pipeline's copies are character-identical to these, because
/// redaction that holds in one path and not the other is worse than none.
pub mod patterns {
    /// Credentials embedded in a URL.
    pub const URL_CREDENTIALS: &str = r"(?i)\b([a-z][a-z0-9+.-]*://)([^/\s:@]+)(:[^/\s@]*)?@";

    /// Tokens recognisable by their own issuer prefix.
    pub const PREFIXED_TOKENS: &str = r"\b(gh[pousr]_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|ASIA[0-9A-Z]{16}|sk-[A-Za-z0-9]{20,}|xox[baprs]-[A-Za-z0-9-]{10,}|glpat-[A-Za-z0-9_-]{20,})";

    /// `NAME=value` where the name says it is a secret.
    ///
    /// Both quote characters are written `\x22` and `\x27` rather than literally, so
    /// the pattern can be embedded in any host syntax — Rust here, a quoted VRL
    /// literal in the log pipeline — without being escaped differently in each and
    /// drifting apart.
    pub const NAMED_SECRET: &str = r"(?i)\b([A-Z0-9_]*(?:SECRET|TOKEN|PASSWORD|PASSWD|PRIVATE_KEY|API_KEY|ACCESS_KEY|CREDENTIAL)[A-Z0-9_]*)(\s*[=:]\s*)(\x22[^\x22]*\x22|\x27[^\x27]*\x27|[^\s\x22\x27]+)";

    /// `Authorization: Bearer …` and friends.
    pub const AUTH_HEADER: &str =
        r"(?i)\b(authorization\s*:\s*|bearer\s+|token\s+)([A-Za-z0-9._~+/=-]{16,})";

    /// The first line of a PEM private key.
    pub const PEM_HEADER: &str = r"-----BEGIN [A-Z ]*PRIVATE KEY-----";

    /// A line that is nothing but a base64 block.
    ///
    /// How the log pipeline suppresses the body of a private key. [`super::Redactor`]
    /// does better — it tracks the block and drops it outright — but that needs state
    /// across lines, and the pipeline sees each line as an independent event with no
    /// memory of the one before it.
    ///
    /// Narrow on purpose: anchored, long, and containing nothing but base64. Real log
    /// output does not look like this, and a key body always does.
    pub const BASE64_BLOCK: &str = r"^[A-Za-z0-9+/]{40,}={0,2}$";
}

/// Credentials embedded in a URL.
///
/// First because the platform itself creates these: a private repository is cloned
/// with a short-lived installation token in the URL, and git prints the URL on
/// failure. The host is kept, since knowing which host was unreachable is the point of
/// the line.
static URL_CREDENTIALS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(patterns::URL_CREDENTIALS).expect("valid pattern"));

/// Tokens recognisable by their own prefix.
///
/// Issuers added these prefixes precisely so that scanners can find them; using them
/// is more accurate than guessing at entropy.
static PREFIXED_TOKENS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(patterns::PREFIXED_TOKENS).expect("valid pattern"));

/// `NAME=value` where the name says it is a secret.
///
/// Matched on the name rather than the value: `DATABASE_PASSWORD=hunter2` is a secret
/// and `hunter2` on its own is not, and a tool that redacted every short word would be
/// useless.
static NAMED_SECRET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(patterns::NAMED_SECRET).expect("valid pattern"));

/// `Authorization: Bearer …` and friends.
static AUTH_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(patterns::AUTH_HEADER).expect("valid pattern"));

/// The first line of a PEM private key.
///
/// The body is handled by the caller blanking the whole block: a key spread over forty
/// lines is not reconstructable from one, but there is no reason to keep any of it.
static PEM_HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(patterns::PEM_HEADER).expect("valid pattern"));

/// Redacts one line.
#[must_use]
pub fn line(input: &str) -> String {
    if PEM_HEADER.is_match(input) {
        // Not a line worth partially keeping.
        return format!("{MASK} private key omitted");
    }

    let masked = URL_CREDENTIALS.replace_all(input, |caps: &regex::Captures| {
        format!("{}{MASK}@", &caps[1])
    });
    let masked = PREFIXED_TOKENS.replace_all(&masked, MASK);
    let masked = NAMED_SECRET.replace_all(&masked, |caps: &regex::Captures| {
        format!("{}{}{MASK}", &caps[1], &caps[2])
    });
    let masked = AUTH_HEADER.replace_all(&masked, |caps: &regex::Captures| {
        format!("{}{MASK}", &caps[1])
    });

    masked.into_owned()
}

/// A line-oriented redactor that also suppresses the body of a PEM block.
///
/// Stateful because a private key spans many lines and none of them individually look
/// like a secret — a per-line matcher would mask the header and store the key.
#[derive(Debug, Default)]
pub struct Redactor {
    inside_private_key: bool,
}

impl Redactor {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            inside_private_key: false,
        }
    }

    #[must_use]
    pub fn redact(&mut self, input: &str) -> Option<String> {
        if self.inside_private_key {
            if input.contains("-----END") {
                self.inside_private_key = false;
            }
            // Dropped entirely rather than masked line by line, which would turn a
            // forty-line key into forty lines of noise.
            return None;
        }

        if PEM_HEADER.is_match(input) {
            self.inside_private_key = !input.contains("-----END");
            return Some(format!("{MASK} private key omitted"));
        }

        Some(line(input))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn a_token_in_a_clone_url_is_removed_but_the_host_is_kept() {
        // The platform's own doing: a private repository is cloned with an
        // installation token in the URL, and git prints the URL when it fails.
        let masked = line(
            "fatal: could not read from https://x-access-token:ghs_16C7e42F292c@github.com/ama/checkout.git",
        );

        assert!(!masked.contains("ghs_16C7e42F292c"));
        assert!(!masked.contains("x-access-token"));
        // Which host was unreachable is the useful part of the line.
        assert!(masked.contains("github.com/ama/checkout.git"));
    }

    #[test]
    fn tokens_are_found_by_their_issuer_prefix() {
        for secret in [
            "ghp_abcdefghijklmnopqrstuvwxyz0123456789",
            "github_pat_11ABCDEFG0abcdefghijkl_mnopqrstuvwxyz",
            "AKIAIOSFODNN7EXAMPLE",
            "sk-abcdefghijklmnopqrstuvwxyz123",
            "xoxb-1234567890-abcdefghij",
            "glpat-abcdefghijklmnopqrstu",
        ] {
            let masked = line(&format!("deploying with {secret} now"));
            assert!(!masked.contains(secret), "{secret} survived");
            assert!(masked.contains("deploying with"), "the line was destroyed");
        }
    }

    #[test]
    fn a_secret_is_recognised_by_the_name_beside_it() {
        let masked = line("DATABASE_PASSWORD=hunter2 STRIPE_SECRET_KEY='sk_live_x' OK=yes");

        assert!(!masked.contains("hunter2"));
        assert!(!masked.contains("sk_live_x"));
        // The names are kept: knowing which variable was set is useful and harmless.
        assert!(masked.contains("DATABASE_PASSWORD="));
        assert!(masked.contains("STRIPE_SECRET_KEY="));
        // And an unrelated variable is untouched.
        assert!(masked.contains("OK=yes"));
    }

    #[test]
    fn authorization_headers_are_masked() {
        let masked = line("curl -H 'Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.abc.def'");

        assert!(!masked.contains("eyJhbGciOiJIUzI1NiJ9"));
        assert!(masked.to_lowercase().contains("authorization"));
    }

    #[test]
    fn ordinary_build_output_is_left_alone() {
        // Over-redaction is why people turn redaction off. These are real lines from
        // the builds this platform runs.
        let untouched = [
            "added 423 packages, and audited 424 packages in 12s",
            "Paketo Buildpack for Node Engine 8.11.0",
            "  Resolving Node Engine version",
            "Compiled successfully in 4.4s",
            "Saving ryokai-registry:5000/ama/checkout:abc123...",
            "*** Images (sha256:33c149e076451c479cb2ee3c32fdc86b740e2178e4041f66c87f33edd3ea96dd):",
            "> next build",
            "Route (app)                              Size     First Load JS",
        ];

        for input in untouched {
            assert_eq!(line(input), input, "needlessly redacted: {input}");
        }
    }

    #[test]
    fn an_image_digest_is_not_mistaken_for_a_secret() {
        // It is long, random-looking, and the single most important thing in the log.
        let digest = "sha256:33c149e076451c479cb2ee3c32fdc86b740e2178e4041f66c87f33edd3ea96dd";
        assert_eq!(line(digest), digest);
    }

    #[test]
    fn a_private_key_block_is_dropped_entirely() {
        let mut redactor = Redactor::new();

        let lines = [
            "writing deploy key",
            "-----BEGIN RSA PRIVATE KEY-----",
            "MIIEpAIBAAKCAQEA3Zx8s0k1TnQ5yY2o1Q8m9Zq7k",
            "aGVsbG8gdGhpcyBpcyBzZWNyZXQga2V5IG1hdGVyaWFs",
            "-----END RSA PRIVATE KEY-----",
            "done",
        ];

        let kept: Vec<String> = lines
            .iter()
            .filter_map(|input| redactor.redact(input))
            .collect();

        // The header becomes one note, the body disappears, and the surrounding lines
        // survive so the log still reads.
        assert_eq!(kept.len(), 3);
        assert_eq!(kept[0], "writing deploy key");
        assert!(kept[1].contains("private key omitted"));
        assert_eq!(kept[2], "done");
        assert!(!kept.iter().any(|l| l.contains("MIIEpAIBAAKCAQEA")));
    }

    #[test]
    fn a_single_line_private_key_does_not_swallow_the_rest_of_the_log() {
        let mut redactor = Redactor::new();

        // A header and footer on one line: the state machine must not stay open, or
        // everything after it is silently dropped.
        let masked = redactor
            .redact("-----BEGIN PRIVATE KEY-----abc-----END PRIVATE KEY-----")
            .unwrap();
        assert!(masked.contains("private key omitted"));

        assert_eq!(redactor.redact("next line").unwrap(), "next line");
    }

    #[test]
    fn redaction_is_idempotent() {
        // Logs get reprocessed. Running it twice must not mangle the mask itself.
        let once = line("TOKEN=ghp_abcdefghijklmnopqrstuvwxyz0123456789");
        assert_eq!(line(&once), once);
    }
}
