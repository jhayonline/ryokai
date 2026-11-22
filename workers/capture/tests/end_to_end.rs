//! A real picture through a real browser. Runs when `CAPTURE_CHROME` names a
//! Chromium executable; skipped otherwise, so CI without a browser stays green.

#![allow(clippy::unwrap_used)]

use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::Html,
    routing::{get, put},
};
use ryokai_capture::{Settings, router};

/// What the fake storage received: content type and bytes, per upload.
type Stored = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

const PAGE: &str = r#"<!doctype html><html><head><title>Hello</title>
<style>body{margin:0;font:48px system-ui;background:#0b0d10;color:#f5f5f5;display:grid;place-items:center;height:100vh}</style>
</head><body><h1>Ideas into code.</h1></body></html>"#;

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    address
}

#[tokio::test]
async fn a_live_page_becomes_a_small_webp_in_storage() {
    let Ok(chrome) = std::env::var("CAPTURE_CHROME") else {
        eprintln!("skipped: set CAPTURE_CHROME to a Chromium executable to run");
        return;
    };

    let site = serve(
        Router::new()
            .route("/", get(|| async { Html(PAGE) }))
            .route(
                "/missing",
                get(|| async { (StatusCode::NOT_FOUND, "gone") }),
            ),
    )
    .await;
    let stored: Stored = Arc::default();
    let storage =
        serve(
            Router::new()
                .route(
                    "/ryokai/{*key}",
                    put(
                        |State(stored): State<Stored>,
                         headers: axum::http::HeaderMap,
                         body: Bytes| async move {
                            let kind = headers["content-type"].to_str().unwrap().to_owned();
                            stored.lock().unwrap().push((kind, body.to_vec()));
                            StatusCode::OK
                        },
                    ),
                )
                .with_state(Arc::clone(&stored)),
        )
        .await;

    let (app, _service) = router(Settings {
        storage_origin: storage.clone(),
        chrome: Some(chrome),
        allow_private: true,
        concurrency: 2,
        max_pictures: 100,
    })
    .await
    .unwrap();
    let capture = serve(app).await;
    let client = reqwest::Client::new();
    let ask = |url: String| {
        let client = client.clone();
        let capture = capture.clone();
        let upload_url = format!("{storage}/ryokai/previews/a.webp");
        async move {
            client
                .post(format!("{capture}/v1/pictures"))
                .json(&serde_json::json!({ "url": url, "upload_url": upload_url }))
                .send()
                .await
                .unwrap()
        }
    };

    // The first picture warms the page machinery; time the second, as `lens` would see.
    let first = ask(format!("{site}/")).await;
    assert_eq!(first.status(), 200, "{}", first.text().await.unwrap());
    let started = Instant::now();
    let second = ask(format!("{site}/")).await;
    let took = started.elapsed();
    let answer: serde_json::Value = second.json().await.unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["width"], 640);
    assert_eq!(answer["height"], 400);
    eprintln!("picture took {took:?}, {} bytes", answer["bytes"]);

    let stored_all = Arc::clone(&stored);
    let stored = stored.lock().unwrap().clone();
    assert_eq!(stored.len(), 2);
    let (kind, webp) = &stored[1];
    assert_eq!(kind, "image/webp");
    if let Ok(path) = std::env::var("CAPTURE_SAVE") {
        std::fs::write(path, webp).unwrap();
    }
    assert_eq!(&webp[0..4], b"RIFF");
    assert_eq!(&webp[8..12], b"WEBP");
    assert!(webp.len() < 120_000, "{} bytes", webp.len());
    assert!(
        took.as_secs_f64() < 5.0,
        "a simple page should take well under 5 s, took {took:?}"
    );

    // Optionally, a real public site, for a feel of real-world timing.
    if let Ok(public) = std::env::var("CAPTURE_PUBLIC_SITE") {
        let started = Instant::now();
        let answer: serde_json::Value = ask(public).await.json().await.unwrap();
        eprintln!("public site: {answer} in {:?}", started.elapsed());
        if let (Ok(path), Some(last)) = (
            std::env::var("CAPTURE_SAVE_PUBLIC"),
            storage_last(&stored_all),
        ) {
            std::fs::write(path, last).unwrap();
        }
    }

    let missing = ask(format!("{site}/missing")).await;
    let answer: serde_json::Value = missing.json().await.unwrap();
    assert_eq!(answer["reason"], "The site answered 404", "{answer}");
}

fn storage_last(stored: &Stored) -> Option<Vec<u8>> {
    stored
        .lock()
        .unwrap()
        .last()
        .map(|(_, bytes)| bytes.clone())
}
