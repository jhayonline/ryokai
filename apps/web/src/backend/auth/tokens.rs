//! Access tokens, and the opaque tokens that are stored only as hashes.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use loco_rs::auth::jwt::{JWT, JWTResult};
use rand::TryRngCore;
use sea_orm::prelude::Uuid;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// Access tokens are short-lived on purpose. Revocation works by refusing to issue a
/// replacement, so this number, not the session's lifetime, is how long a stolen
/// access token stays useful.
pub const ACCESS_TOKEN_TTL_SECONDS: u64 = 15 * 60;

/// Refresh tokens live this long unless rotated, revoked or reused.
pub const REFRESH_TOKEN_TTL_SECONDS: u64 = 30 * 24 * 60 * 60;
pub const EMAIL_VERIFICATION_TTL_SECONDS: u64 = 24 * 60 * 60;
pub const PASSWORD_RESET_TTL_SECONDS: u64 = 60 * 60;
/// An invitation's set-a-password link. Stored as a password-reset token, but given
/// a week rather than an hour: an invitation is often read the next working day,
/// and an expired one has to be re-sent by someone else.
pub const INVITATION_TTL_SECONDS: u64 = 7 * 24 * 60 * 60;

/// Tolerance for clock skew between the signer and the verifier.
const ISSUED_AT_SKEW_SECONDS: u64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessClaims {
    pub user_id: Uuid,
    /// Carried so that revoking a session also refuses its access tokens.
    pub session_id: Uuid,
    pub issued_at: u64,
    pub expires_at: u64,
}

/// Signs an access token for a user's session.
///
/// Loco's [`JWT`] pins one HMAC algorithm, rejects a header asking for any other, and
/// checks the signature before it parses the claims. That ordering is the property
/// that matters: nothing reads attacker-controlled structure until the bytes are
/// shown to be ours.
///
/// # Errors
///
/// Returns the JWT error if the token cannot be serialized or signed.
pub fn mint_access(jwt: &JWT, user_id: Uuid, session_id: Uuid) -> JWTResult<String> {
    let mut claims = Map::new();
    claims.insert("sid".to_owned(), Value::String(session_id.to_string()));
    claims.insert("iat".to_owned(), Value::from(now()));
    jwt.generate_token(ACCESS_TOKEN_TTL_SECONDS, user_id.to_string(), claims)
}

/// The claims of a currently valid access token, or `None` for any other input.
#[must_use]
pub fn verify_access(jwt: &JWT, token: &str) -> Option<AccessClaims> {
    verify_access_at(jwt, token, now())
}

/// [`verify_access`] against an explicit clock, so expiry can be tested.
#[must_use]
pub fn verify_access_at(jwt: &JWT, token: &str, now: u64) -> Option<AccessClaims> {
    let data = jwt.validate(token).ok()?;
    let user_id = Uuid::parse_str(&data.claims.pid).ok()?;
    let session_id = Uuid::parse_str(data.claims.claims.get("sid")?.as_str()?).ok()?;
    let issued_at = data.claims.claims.get("iat")?.as_u64()?;
    let expires_at = issued_at.checked_add(ACCESS_TOKEN_TTL_SECONDS)?;

    if expires_at <= now || issued_at > now.saturating_add(ISSUED_AT_SKEW_SECONDS) {
        return None;
    }
    Some(AccessClaims {
        user_id,
        session_id,
        issued_at,
        expires_at,
    })
}

/// A token handed to the client once and stored only as its hash.
pub struct OpaqueToken {
    /// Sent to the client exactly once. Never stored, never logged.
    pub token: String,
    pub hash: [u8; 32],
}

impl std::fmt::Debug for OpaqueToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpaqueToken")
            .field("token", &"[redacted]")
            .finish_non_exhaustive()
    }
}

/// 32 bytes from the operating system's CSPRNG.
///
/// Hashed with SHA-256 rather than a password hash: there is no low-entropy secret
/// to slow an attacker down over, and this lookup is on the path of every refresh.
#[must_use]
pub fn new_opaque() -> OpaqueToken {
    let mut bytes = [0u8; 32];
    // There is no safe fallback for a missing OS random source: refusing to mint a
    // credential is the correct failure.
    rand::rngs::OsRng
        .try_fill_bytes(&mut bytes)
        .expect("the operating system's random source must be available");
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let hash = hash_opaque(&token);
    OpaqueToken { token, hash }
}

#[must_use]
pub fn hash_opaque(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}
