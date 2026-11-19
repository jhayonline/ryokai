mod support;

use ryokai_web_ui::backend::entrypoint::{EntryMode, entry_mode};

#[tokio::test]
#[serial_test::file_serial]
async fn loco_serves_the_existing_leptos_document() {
    let app = support::TestApp::boot().await;
    let response = app.get("/").await;
    assert_eq!(response.status(), 200);
    assert!(response.text().contains("Your code"));
    assert!(response.text().contains("/pkg/ryokai-web-ui.css"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn unknown_api_route_is_not_rendered_as_a_leptos_page() {
    let response = support::TestApp::boot()
        .await
        .get("/api/does-not-exist")
        .await;
    assert_eq!(response.status(), 404);
    assert!(!response.text().contains("Page not found"));
    assert!(
        !response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("text/html"))
    );
}

#[test]
fn cargo_leptos_without_arguments_selects_server_mode() {
    assert_eq!(entry_mode(1, true), EntryMode::CargoLeptosServer);
    assert_eq!(entry_mode(2, true), EntryMode::LocoCli);
}
