//! Decrypting a secret bundle.
//!
//! The byte layout is `nonce(12) || ciphertext || tag(16)`, which is what the API
//! writes. This is the only place in the platform that turns a bundle back into
//! plaintext, and the result goes straight into a Kubernetes Secret — it is never
//! logged, never returned over HTTP, and never held longer than one reconcile.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;

const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

pub fn decrypt(key: &[u8; 32], sealed: &[u8]) -> Result<BTreeMap<String, String>> {
    if sealed.len() < NONCE_LEN + TAG_LEN {
        bail!(
            "secret bundle is {} bytes, shorter than a nonce and a tag",
            sealed.len()
        );
    }

    let (nonce_bytes, ciphertext) = sealed.split_at(NONCE_LEN);

    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let plaintext = cipher
        .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        // The error is deliberately vague: a decryption failure means the wrong key
        // or tampered bytes, and neither is improved by describing which.
        .map_err(|_| anyhow::anyhow!("secret bundle could not be decrypted"))?;

    let values: BTreeMap<String, String> = serde_json::from_slice(&plaintext)
        .context("secret bundle is not a JSON object of strings")?;

    Ok(values)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use aes_gcm::AeadCore;
    use aes_gcm::aead::OsRng;

    fn seal(key: &[u8; 32], values: &BTreeMap<String, String>) -> Vec<u8> {
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let plaintext = serde_json::to_vec(values).expect("serialises");
        let ciphertext = cipher
            .encrypt(&nonce, plaintext.as_ref())
            .expect("encrypts");

        let mut sealed = nonce.to_vec();
        sealed.extend_from_slice(&ciphertext);
        sealed
    }

    fn key() -> [u8; 32] {
        [7u8; 32]
    }

    #[test]
    fn round_trips() {
        let values = BTreeMap::from([
            ("DATABASE_URL".to_owned(), "postgres://host/db".to_owned()),
            ("EMPTY".to_owned(), String::new()),
        ]);

        let sealed = seal(&key(), &values);
        assert_eq!(decrypt(&key(), &sealed).expect("decrypts"), values);
    }

    /// A bundle produced by the TypeScript side, pinned.
    ///
    /// This is the test that matters: the API seals env vars and the controller opens
    /// them, in different languages, and nothing else checks that they agree. A change
    /// to either byte layout breaks a deploy's configuration silently — the pod starts
    /// with no variables, or with the wrong ones — so the agreement is asserted here
    /// against bytes the other implementation actually wrote.
    ///
    /// Regenerate with:
    ///   RYOKAI_SECRET_KEY=$(python3 -c 'import base64;print(base64.b64encode(bytes([7])*32).decode())') \
    ///   bun -e 'const {seal}=await import("./src/server/secrets.ts"); \
    ///           console.log(seal({…}).toString("base64"))'
    const SEALED_BY_THE_API: &str = "0OaPd+dX5zXJC14Ckg7uU/VB0NjsdeIKdCnK3cRmkcMZKfrneOs7SbI1HAV3SAum7E9HPAlAjxXEFd6NLV0vgAFjc+FDRsMaats2iA/bg6LOSGL+AfLxcf7plAuBmQ4628w=";

    #[test]
    fn opens_a_bundle_sealed_by_the_api() {
        use base64::Engine as _;
        let sealed = base64::engine::general_purpose::STANDARD
            .decode(SEALED_BY_THE_API)
            .expect("valid base64 fixture");

        let values = decrypt(&key(), &sealed).expect("the API's bundle decrypts");

        assert_eq!(
            values.get("DATABASE_URL").map(String::as_str),
            Some("postgres://host/db")
        );
        // An empty value is a value, not an absent variable.
        assert_eq!(values.get("EMPTY").map(String::as_str), Some(""));
        // UTF-8 survives the round trip; a cedi sign in a value is not exotic here.
        assert_eq!(values.get("UNICODE").map(String::as_str), Some("Accra ₵"));
    }

    #[test]
    fn refuses_the_wrong_key() {
        let sealed = seal(&key(), &BTreeMap::from([("A".to_owned(), "b".to_owned())]));
        assert!(decrypt(&[8u8; 32], &sealed).is_err());
    }

    #[test]
    fn refuses_tampered_ciphertext() {
        let mut sealed = seal(&key(), &BTreeMap::from([("A".to_owned(), "b".to_owned())]));
        let last = sealed.len() - 1;
        sealed[last] ^= 0xff;

        // This is the whole point of GCM over a bare cipher: a flipped bit is caught
        // rather than decrypted into something plausible.
        assert!(decrypt(&key(), &sealed).is_err());
    }

    #[test]
    fn refuses_something_too_short_to_be_a_bundle() {
        assert!(decrypt(&key(), &[0u8; 8]).is_err());
    }

    #[test]
    fn errors_do_not_say_why() {
        // A decryption failure means the wrong key or tampered bytes. Saying which
        // helps nobody who is entitled to know and helps anybody who is not.
        let sealed = seal(&key(), &BTreeMap::from([("A".to_owned(), "b".to_owned())]));
        let message = decrypt(&[8u8; 32], &sealed).unwrap_err().to_string();

        assert_eq!(message, "secret bundle could not be decrypted");
    }
}
