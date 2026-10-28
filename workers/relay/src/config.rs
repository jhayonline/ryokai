//! Configuration, read once at startup.

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub listen: String,

    /// The same key the API signs log tokens with.
    pub token_key: Vec<u8>,

    /// The dashboard's origin, which is the only one allowed to open a stream.
    pub app_origin: String,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let token_key = {
            let raw = required("TOKEN_SIGNING_KEY")?;
            let key = B64
                .decode(raw.trim())
                .context("TOKEN_SIGNING_KEY is not valid base64")?;

            if key.len() < 32 {
                bail!(
                    "TOKEN_SIGNING_KEY must decode to at least 32 bytes, got {}",
                    key.len()
                );
            }
            key
        };

        Ok(Self {
            database_url: required("RYOKAI_RELAY_DATABASE_URL")?,
            listen: optional("RYOKAI_RELAY_LISTEN", "0.0.0.0:8081"),
            token_key,
            app_origin: optional("APP_ORIGIN", "http://localhost:3000"),
        })
    }
}

fn required(name: &str) -> Result<String> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => bail!("{name} is not set"),
    }
}

fn optional(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}
