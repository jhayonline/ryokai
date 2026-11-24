//! The `lens` binary.
//!
//! Configuration:
//! - `RYOKAI_LENS_DATABASE_URL`: Postgres, as `ryokai_lens`
//! - `LENS_CAPTURE_URL`: the `capture` service, e.g. `http://capture.ryokai-system:8090`
//! - `LENS_STORAGE_ENDPOINT`, `LENS_STORAGE_BUCKET`, `LENS_STORAGE_REGION`,
//!   `LENS_STORAGE_ACCESS_KEY`, `LENS_STORAGE_SECRET_KEY`: object storage, as
//!   `capture` reaches it
//! - `RYOKAI_SITES_PORT`: the port sites are published on, when it is not 443

use std::time::Duration;

use anyhow::{Context as _, Result};
use ryokai_lens::{Camera, pass, storage::Storage, store::Store};

fn required(name: &str) -> Result<String> {
    std::env::var(name).with_context(|| format!("{name} is required"))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let database_url = required("RYOKAI_LENS_DATABASE_URL")?;
    let camera = Camera::new(&required("LENS_CAPTURE_URL")?)?.with_sites_port(
        std::env::var("RYOKAI_SITES_PORT")
            .ok()
            .and_then(|port| port.trim().parse().ok()),
    );
    let storage = Storage::new(
        &required("LENS_STORAGE_ENDPOINT")?,
        &std::env::var("LENS_STORAGE_BUCKET").unwrap_or_else(|_| "ryokai".to_owned()),
        &std::env::var("LENS_STORAGE_REGION").unwrap_or_else(|_| "us-east-1".to_owned()),
        &required("LENS_STORAGE_ACCESS_KEY")?,
        &required("LENS_STORAGE_SECRET_KEY")?,
    )?;
    let mut store = Store::connect(&database_url).await?;
    tracing::info!("lens is watching for releases");

    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = tokio::signal::ctrl_c() => return Ok(()),
        }
        if !store.is_usable() {
            store = Store::connect(&database_url).await?;
        }
        if let Err(error) = pass(&store, &storage, &camera).await {
            tracing::warn!(%error, "a pass failed; trying again shortly");
        }
    }
}
