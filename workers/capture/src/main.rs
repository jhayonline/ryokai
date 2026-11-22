//! The `capture` binary. See the library for what it does.

use anyhow::Result;
use ryokai_capture::{Settings, router};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let (app, service) = router(Settings::from_env()?).await?;
    let listen = std::env::var("CAPTURE_LISTEN").unwrap_or_else(|_| "0.0.0.0:8090".to_owned());
    let listener = tokio::net::TcpListener::bind(&listen).await?;
    tracing::info!(%listen, "capture is ready");

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {
                () = service.retired() => tracing::info!("retiring after its picture budget"),
                _ = tokio::signal::ctrl_c() => {}
            }
        })
        .await?;
    Ok(())
}
