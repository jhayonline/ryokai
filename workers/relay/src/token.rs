//! The short-lived tokens that authorise a log stream.
//!
//! A viewer arrives with a token the API minted after checking their membership and
//! their capability. This process verifies a signature and an expiry; it does not
//! re-decide who may see what. That keeps the authorisation rules in one place and
//! keeps this process — which holds the open sockets and faces the public internet —
//! as simple as possible.
//!
//! The token travels in the query string, not a header, because `EventSource` cannot
//! set headers. That makes it a URL that grants read access to one resource for a few
//! minutes, so it is scoped to exactly one resource and expires quickly.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;
use subtle::ConstantTimeEq;
use uuid::Uuid;

/// What a token may be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// One deployment's build log.
    Build,
    /// One environment's runtime logs.
    Environment,
}

impl Scope {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Environment => "env",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claims {
    pub scope: Scope,
    /// The deployment or environment this token is for.
    pub subject: Uuid,
    pub workspace: Uuid,
}

#[derive(Deserialize)]
struct Payload {
    /// "build" or "env".
    k: String,
    /// Subject id.
    i: String,
    /// Workspace id.
    w: String,
    /// Expiry, seconds since the epoch.
    e: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Rejection {
    Malformed,
    BadSignature,
    Expired,
    /// Valid, but issued for a different resource than the one being requested.
    WrongResource,
}

/// Verifies a token and checks it was issued for this exact resource.
///
/// The signature is checked before the payload is parsed, and the algorithm is fixed:
/// there is no field in the token that can ask for anything else.
pub fn verify(
    token: &str,
    key: &[u8],
    expected_scope: Scope,
    expected_subject: Uuid,
    now: i64,
) -> Result<Claims, Rejection> {
    let mut parts = token.split('.');
    let (Some(version), Some(payload), Some(signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Rejection::Malformed);
    };

    if version != "v1" {
        return Err(Rejection::Malformed);
    }

    let presented = B64.decode(signature).map_err(|_| Rejection::Malformed)?;

    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| Rejection::Malformed)?;
    mac.update(format!("v1.{payload}").as_bytes());
    let expected = mac.finalize().into_bytes();

    // Constant time, and length-checked first: a comparison that returns early on the
    // first differing byte leaks how much of a guess was correct.
    if presented.len() != expected.len() || presented.ct_eq(&expected).unwrap_u8() != 1 {
        return Err(Rejection::BadSignature);
    }

    // Only now is any of it parsed.
    let decoded = B64.decode(payload).map_err(|_| Rejection::Malformed)?;
    let claims: Payload = serde_json::from_slice(&decoded).map_err(|_| Rejection::Malformed)?;

    if claims.e <= now {
        return Err(Rejection::Expired);
    }

    let subject = Uuid::parse_str(&claims.i).map_err(|_| Rejection::Malformed)?;
    let workspace = Uuid::parse_str(&claims.w).map_err(|_| Rejection::Malformed)?;

    // A token for one build must not open another, and a build token must not open an
    // environment's runtime logs.
    if claims.k != expected_scope.as_str() || subject != expected_subject {
        return Err(Rejection::WrongResource);
    }

    Ok(Claims {
        scope: expected_scope,
        subject,
        workspace,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    const KEY: &[u8] = &[9u8; 32];
    const SUBJECT: &str = "11111111-1111-4111-8111-111111111111";
    const WORKSPACE: &str = "22222222-2222-4222-8222-222222222222";

    fn mint(kind: &str, subject: &str, expiry: i64, key: &[u8]) -> String {
        let payload = B64.encode(
            serde_json::json!({ "k": kind, "i": subject, "w": WORKSPACE, "e": expiry }).to_string(),
        );
        let mut mac = Hmac::<Sha256>::new_from_slice(key).unwrap();
        mac.update(format!("v1.{payload}").as_bytes());
        format!("v1.{payload}.{}", B64.encode(mac.finalize().into_bytes()))
    }

    fn subject() -> Uuid {
        Uuid::parse_str(SUBJECT).unwrap()
    }

    #[test]
    fn accepts_a_token_issued_for_this_resource() {
        let token = mint("build", SUBJECT, 2_000, KEY);
        let claims = verify(&token, KEY, Scope::Build, subject(), 1_000).expect("accepted");

        assert_eq!(claims.scope, Scope::Build);
        assert_eq!(claims.subject, subject());
        assert_eq!(claims.workspace.to_string(), WORKSPACE);
    }

    /// A token the TypeScript side actually minted, pinned.
    ///
    /// The API mints and this verifies, in two languages, and nothing else checks
    /// they agree on the signed bytes or the field names. A mismatch would mean every
    /// log stream returns 403 — which reads like a permissions bug rather than a
    /// format one.
    ///
    /// Regenerate with:
    ///   TOKEN_SIGNING_KEY=$(python3 -c 'import base64;print(base64.b64encode(bytes([9])*32).decode())') \
    ///   bun -e '… mintLogToken("build", subject, workspace, new Date(1800000000000-300000)) …'
    const MINTED_BY_THE_API: &str = "v1.eyJrIjoiYnVpbGQiLCJpIjoiMTExMTExMTEtMTExMS00MTExLTgxMTEtMTExMTExMTExMTExIiwidyI6IjIyMjIyMjIyLTIyMjItNDIyMi04MjIyLTIyMjIyMjIyMjIyMiIsImUiOjE4MDAwMDAwMDB9.HVXv4p-hWWbRhB8nVFiUwydRcaY18H5tAdpvyPj-y6A";

    #[test]
    fn accepts_a_token_minted_by_the_api() {
        let claims = verify(
            MINTED_BY_THE_API,
            KEY,
            Scope::Build,
            subject(),
            1_799_999_000,
        )
        .expect("the API's token verifies");

        assert_eq!(claims.workspace.to_string(), WORKSPACE);
    }

    #[test]
    fn the_api_token_still_expires() {
        assert_eq!(
            verify(
                MINTED_BY_THE_API,
                KEY,
                Scope::Build,
                subject(),
                1_800_000_001
            ),
            Err(Rejection::Expired)
        );
    }

    #[test]
    fn rejects_another_key() {
        let token = mint("build", SUBJECT, 2_000, &[1u8; 32]);
        assert_eq!(
            verify(&token, KEY, Scope::Build, subject(), 1_000),
            Err(Rejection::BadSignature)
        );
    }

    #[test]
    fn rejects_an_expired_token() {
        let token = mint("build", SUBJECT, 1_000, KEY);
        assert_eq!(
            verify(&token, KEY, Scope::Build, subject(), 1_000),
            Err(Rejection::Expired)
        );
    }

    // The reason the token names its resource: it travels in a URL, and a URL gets
    // pasted into chats and bug reports.
    #[test]
    fn rejects_a_token_for_a_different_build() {
        let token = mint("build", "33333333-3333-4333-8333-333333333333", 2_000, KEY);
        assert_eq!(
            verify(&token, KEY, Scope::Build, subject(), 1_000),
            Err(Rejection::WrongResource)
        );
    }

    #[test]
    fn rejects_a_build_token_used_for_runtime_logs() {
        let token = mint("build", SUBJECT, 2_000, KEY);
        assert_eq!(
            verify(&token, KEY, Scope::Environment, subject(), 1_000),
            Err(Rejection::WrongResource)
        );
    }

    #[test]
    fn rejects_a_tampered_payload() {
        let token = mint("build", SUBJECT, 2_000, KEY);
        let mut parts: Vec<&str> = token.split('.').collect();
        let forged = B64.encode(
            serde_json::json!({ "k": "env", "i": SUBJECT, "w": WORKSPACE, "e": 9_999_999 })
                .to_string(),
        );
        parts[1] = &forged;

        assert_eq!(
            verify(&parts.join("."), KEY, Scope::Environment, subject(), 1_000),
            Err(Rejection::BadSignature)
        );
    }

    #[test]
    fn rejects_malformed_tokens_without_panicking() {
        for token in [
            "",
            "v1",
            "v1.",
            "v1..",
            "v1.abc",
            "v2.abc.def",
            "v1.not-base64!.zzz",
            "v1.abc.def.ghi",
        ] {
            let outcome = verify(token, KEY, Scope::Build, subject(), 1_000);
            assert!(outcome.is_err(), "accepted {token:?}");
        }
    }

    #[test]
    fn a_short_signature_is_rejected_rather_than_compared() {
        let token = mint("build", SUBJECT, 2_000, KEY);
        let truncated = {
            let parts: Vec<&str> = token.split('.').collect();
            format!("{}.{}.{}", parts[0], parts[1], &parts[2][..8])
        };

        assert_eq!(
            verify(&truncated, KEY, Scope::Build, subject(), 1_000),
            Err(Rejection::BadSignature)
        );
    }
}
