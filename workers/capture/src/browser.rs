//! One warm headless Chromium, and one isolated context per picture.
//!
//! Starting a browser costs a second or more and starting a pod several more, so the
//! browser stays up between pictures. Isolation comes from browser contexts instead:
//! each picture gets a fresh one (its own cookies, storage and cache) that is closed
//! as soon as the picture is taken, and the process exits after a fixed number of
//! pictures so nothing a site leaves behind survives for long.

use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow};
use base64::Engine as _;
use chromiumoxide::{
    Browser, BrowserConfig,
    cdp::browser_protocol::{
        emulation::SetDeviceMetricsOverrideParams,
        page::{
            CaptureScreenshotFormat, CaptureScreenshotParams, EventLifecycleEvent,
            SetLifecycleEventsEnabledParams, Viewport,
        },
        target::{CreateBrowserContextParams, CreateTargetParams, DisposeBrowserContextParams},
    },
};
use futures::StreamExt as _;
use url::Url;

/// The viewport a site is loaded at: a common laptop screen.
pub const VIEWPORT: (u32, u32) = (1280, 800);
/// The picture is half that, which is plenty for a card and keeps it around 50 KB.
pub const SCALE: f64 = 0.5;
/// WebP quality. Text stays legible at the card's size; the file stays small.
const QUALITY: i64 = 70;
/// How long to wait for the network to go quiet after the page loads.
const SETTLE: Duration = Duration::from_secs(8);

/// Waits, briefly, for what the first screen shows to actually be drawn: web fonts,
/// and every image inside the viewport fully decoded. "The network went quiet" is not
/// enough on its own: a large photo can still be arriving, and the picture then shows
/// its top strip over a dark box. Images further down the page are not waited for.
const FIRST_SCREEN_READY: &str = r#"(async () => {
  const deadline = new Promise((done) => setTimeout(done, 2500));
  const onScreen = [...document.images].filter((image) => {
    const box = image.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && box.bottom > 0 && box.top < innerHeight;
  });
  const drawn = Promise.all([
    document.fonts ? document.fonts.ready : null,
    ...onScreen.map((image) => image.decode().catch(() => null)),
  ]);
  await Promise.race([drawn, deadline]);
  return onScreen.length;
})()"#;

/// A finished picture.
#[derive(Debug)]
pub struct Picture {
    pub webp: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Why a page could not be pictured, in words for the project page.
#[derive(Debug)]
pub enum Failure {
    Status(u16),
    Unreachable,
    Browser(anyhow::Error),
}

impl Failure {
    #[must_use]
    pub fn reason(&self) -> String {
        match self {
            Self::Status(status) => format!("The site answered {status}"),
            Self::Unreachable => "The site could not be reached".to_owned(),
            Self::Browser(_) => "The picture could not be taken".to_owned(),
        }
    }
}

pub struct Warm {
    browser: Browser,
}

impl std::fmt::Debug for Warm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Warm").finish_non_exhaustive()
    }
}

impl Warm {
    /// Starts the browser and keeps its event loop running.
    ///
    /// # Errors
    ///
    /// Returns an error if Chromium cannot be started.
    pub async fn launch(executable: Option<&str>) -> Result<Self> {
        let mut config = BrowserConfig::builder()
            .new_headless_mode()
            .window_size(VIEWPORT.0, VIEWPORT.1)
            .args([
                // The pod is the sandbox: no capabilities, no credentials, egress to
                // the public internet only. Chromium's own sandbox needs privileges
                // the pod deliberately does not have.
                "--no-sandbox",
                "--disable-dev-shm-usage",
                "--disable-gpu",
                "--hide-scrollbars",
                "--mute-audio",
                "--no-first-run",
                "--disable-background-networking",
                "--disable-extensions",
                "--disable-sync",
                "--metrics-recording-only",
            ]);
        if let Some(path) = executable {
            config = config.chrome_executable(path);
        }
        let config = config.build().map_err(|error| anyhow!(error))?;
        let (browser, mut handler) = Browser::launch(config)
            .await
            .context("could not start Chromium")?;
        tokio::spawn(async move {
            while let Some(event) = handler.next().await {
                if event.is_err() {
                    tracing::debug!("browser event loop saw an error; continuing");
                }
            }
            tracing::error!("the browser's event loop ended");
        });
        Ok(Self { browser })
    }

    /// Loads `url` in a fresh context and returns a WebP of the first screen.
    ///
    /// # Errors
    ///
    /// A [`Failure`] the page can show.
    pub async fn picture(&self, url: &Url) -> Result<Picture, Failure> {
        let started = Instant::now();
        let context = self
            .browser
            .create_browser_context(CreateBrowserContextParams::default())
            .await
            .map_err(|error| Failure::Browser(error.into()))?;
        let result = self.in_context(context.clone(), url).await;
        // Closed whatever happened: its cookies, storage and cache go with it.
        if let Err(error) = self
            .browser
            .execute(DisposeBrowserContextParams::new(context))
            .await
        {
            tracing::warn!(%error, "could not close a browser context");
        }
        tracing::info!(
            elapsed_ms = started.elapsed().as_millis() as u64,
            ok = result.is_ok(),
            "picture"
        );
        result
    }

    async fn in_context(
        &self,
        context: chromiumoxide::cdp::browser_protocol::browser::BrowserContextId,
        url: &Url,
    ) -> Result<Picture, Failure> {
        let target = CreateTargetParams::builder()
            .url("about:blank")
            .browser_context_id(context)
            .build()
            .map_err(|error| Failure::Browser(anyhow!(error)))?;
        let page = self
            .browser
            .new_page(target)
            .await
            .map_err(|error| Failure::Browser(error.into()))?;
        let browser_error = |error: chromiumoxide::error::CdpError| Failure::Browser(error.into());

        page.execute(SetDeviceMetricsOverrideParams::new(
            i64::from(VIEWPORT.0),
            i64::from(VIEWPORT.1),
            1.0,
            false,
        ))
        .await
        .map_err(browser_error)?;
        page.execute(SetLifecycleEventsEnabledParams::new(true))
            .await
            .map_err(browser_error)?;
        let mut lifecycle = page
            .event_listener::<EventLifecycleEvent>()
            .await
            .map_err(browser_error)?;

        if page.goto(url.as_str()).await.is_err() {
            let _ = page.close().await;
            return Err(Failure::Unreachable);
        }

        // The document's own status, from the browser's navigation timing.
        let status: u16 = page
            .evaluate("performance.getEntriesByType('navigation')[0]?.responseStatus ?? 0")
            .await
            .ok()
            .and_then(|value| value.into_value::<u16>().ok())
            .unwrap_or(0);
        if status != 0 && !(200..300).contains(&status) {
            let _ = page.close().await;
            return Err(Failure::Status(status));
        }

        // Most of a first screen is ready at `load`; late fonts and images arrive
        // soon after. Wait for the network to go quiet, but never long.
        let _ = tokio::time::timeout(SETTLE, async {
            while let Some(event) = lifecycle.next().await {
                if event.name == "networkIdle" {
                    break;
                }
            }
        })
        .await;

        let _ = page.evaluate_expression(FIRST_SCREEN_READY).await;

        let screenshot = page
            .execute(
                CaptureScreenshotParams::builder()
                    .format(CaptureScreenshotFormat::Webp)
                    .quality(QUALITY)
                    .clip(Viewport {
                        x: 0.0,
                        y: 0.0,
                        width: f64::from(VIEWPORT.0),
                        height: f64::from(VIEWPORT.1),
                        scale: SCALE,
                    })
                    .build(),
            )
            .await
            .map_err(browser_error)?;
        let _ = page.close().await;

        let encoded: &str = screenshot.result.data.as_ref();
        let webp = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .map_err(|error| Failure::Browser(error.into()))?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (width, height) = (
            (f64::from(VIEWPORT.0) * SCALE) as u32,
            (f64::from(VIEWPORT.1) * SCALE) as u32,
        );
        Ok(Picture {
            webp,
            width,
            height,
        })
    }
}
