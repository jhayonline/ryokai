//! Password hashing and policy.
//!
//! Argon2id through Loco's hasher. Hashing is deliberately slow, so it runs on the
//! blocking pool rather than stalling the async executor. The parameters are stored
//! inside each hash, so strengthening them later means rehashing at the next
//! successful sign-in, not a migration.

use std::sync::OnceLock;

/// Length is the only rule. Composition rules push people towards `Password1!`,
/// which is weaker than a long passphrase and more likely to be reused.
pub const PASSWORD_MIN_CHARS: usize = 12;
pub const PASSWORD_MAX_BYTES: usize = 200;

/// Why a proposed password is unacceptable, or `None` when it is fine.
#[must_use]
pub fn complaint(plaintext: &str) -> Option<String> {
    if plaintext.chars().count() < PASSWORD_MIN_CHARS {
        return Some(format!(
            "Password must be at least {PASSWORD_MIN_CHARS} characters."
        ));
    }
    if plaintext.len() > PASSWORD_MAX_BYTES {
        return Some(format!(
            "Password must be at most {PASSWORD_MAX_BYTES} bytes."
        ));
    }
    None
}

/// # Errors
///
/// Returns an error if hashing fails or the blocking task cannot run.
pub async fn hash(plaintext: String) -> loco_rs::Result<String> {
    tokio::task::spawn_blocking(move || loco_rs::hash::hash_password(&plaintext))
        .await
        .map_err(loco_rs::Error::wrap)?
}

/// `false` for a wrong password, a malformed hash, or a failed blocking task.
pub async fn verify(plaintext: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || loco_rs::hash::verify_password(&plaintext, &hash))
        .await
        .unwrap_or(false)
}

/// Spends the same time as [`verify`] when the account was not found.
///
/// Without it, the response time tells an attacker which email addresses are
/// registered, which turns the sign-in form into an account enumerator.
pub async fn burn_verification_time(plaintext: String) {
    let decoy = decoy_hash().to_owned();
    let _ = verify(plaintext, decoy).await;
}

/// A real Argon2id hash of a random value nobody knows, made once per process with
/// the same parameters as real hashes so verifying against it costs the same.
fn decoy_hash() -> &'static str {
    static DECOY: OnceLock<String> = OnceLock::new();
    DECOY.get_or_init(|| {
        let unknowable = super::tokens::new_opaque().token;
        loco_rs::hash::hash_password(&unknowable).unwrap_or_default()
    })
}
