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
