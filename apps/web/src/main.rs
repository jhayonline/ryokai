#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    if let Err(error) = ryokai_web_ui::backend::entrypoint::run().await {
        eprintln!(
            "Ryokai failed to start: {}",
            ryokai_web_ui::backend::app::RyokaiApp::safe_boot_error(&error)
        );
        std::process::exit(1);
    }
}

#[cfg(not(feature = "ssr"))]
fn main() {}
