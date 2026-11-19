mod support;

#[tokio::test]
#[serial_test::file_serial]
async fn loco_exposes_liveness_and_compatibility_health() {
    let app = support::TestApp::boot().await;
    assert_eq!(app.get("/_ping").await.status(), 200);
    let response = app.get("/api/health").await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.json(), serde_json::json!({"status": "ok"}));
}

#[tokio::test]
#[serial_test::file_serial]
async fn readiness_fails_cleanly_when_database_is_unavailable() {
    let response =
        support::TestApp::boot_with_database_url("postgres://ryokai:secret@127.0.0.1:1/ryokai")
            .await;
    assert!(!response.stderr.contains("secret"));
    assert!(response.stderr.contains("database"));
}
