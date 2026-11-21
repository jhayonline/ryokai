//! `POST /api/webhooks/github`, over HTTP, with the app running as `ryokai_app`.

mod support;

use hmac::{Hmac, Mac};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{Value, json};
use sha2::Sha256;
use support::{
    TestApp, TestResponse,
    fake_github::{FakeGithub, WEBHOOK_SECRET},
};

const PATH: &str = "/api/webhooks/github";

async fn boot() -> TestApp {
    let app = TestApp::boot().await;
    app.use_github(FakeGithub::start().await.config());
    app
}

fn sign(body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(WEBHOOK_SECRET.as_bytes()).unwrap();
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

async fn deliver(app: &TestApp, event: &str, delivery: &str, payload: &Value) -> TestResponse {
    let body = serde_json::to_vec(payload).unwrap();
    let signature = sign(&body);
    app.post_raw(
        PATH,
        &body,
        &[
            ("x-github-event", event),
            ("x-github-delivery", delivery),
            ("x-hub-signature-256", &signature),
            ("content-type", "application/json"),
        ],
    )
    .await
}

fn push(reference: &str, after: &str) -> Value {
    json!({
        "ref": reference,
        "after": after,
        "deleted": false,
        "installation": { "id": 100 },
        "repository": { "id": 7, "full_name": "northstar/web" },
        "head_commit": { "id": after, "message": "Fix the checkout\n\nLong body." },
    })
}

fn pull_request(action: &str, head_repository: Option<u64>) -> Value {
    json!({
        "action": action,
        "installation": { "id": 100 },
        "repository": { "id": 7, "full_name": "northstar/web" },
        "pull_request": {
            "number": 42,
            "title": "Add a dark mode\nmore",
            "head": {
                "ref": "dark-mode",
                "sha": "b".repeat(40),
                "repo": head_repository.map(|id| json!({ "id": id })),
            },
        },
    })
}

async fn events(app: &TestApp) -> Vec<Value> {
    app.owner()
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT to_jsonb(e) AS row FROM git_events e ORDER BY received_at",
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<Value>("", "row").unwrap())
        .collect()
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_signed_push_is_recorded_for_the_builder() {
    let app = boot().await;
    let commit = "a".repeat(40);
    let response = deliver(
        &app,
        "push",
        "delivery-1",
        &push("refs/heads/main", &commit),
    )
    .await;
    assert_eq!(response.status(), 204, "{}", response.text());

    let recorded = events(&app).await;
    assert_eq!(recorded.len(), 1);
    let event = &recorded[0];
    assert_eq!(event["event_name"], "push");
    assert_eq!(event["delivery_id"], "delivery-1");
    assert_eq!(event["installation_id"], "100");
    assert_eq!(event["repository_id"], "7");
    assert_eq!(event["branch"], "main");
    assert_eq!(event["commit_sha"], commit);
    assert_eq!(event["commit_message"], "Fix the checkout");
    assert_eq!(event["processed_at"], Value::Null);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_redelivery_is_answered_204_and_stored_once() {
    let app = boot().await;
    let payload = push("refs/heads/main", &"a".repeat(40));
    for _ in 0..2 {
        let response = deliver(&app, "push", "delivery-1", &payload).await;
        assert_eq!(response.status(), 204, "{}", response.text());
    }
    assert_eq!(events(&app).await.len(), 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_unsigned_or_badly_signed_delivery_changes_nothing() {
    let app = boot().await;
    let body = serde_json::to_vec(&push("refs/heads/main", &"a".repeat(40))).unwrap();
    let mut tampered = body.clone();
    tampered.extend_from_slice(b" ");
    let good = sign(&body);

    for (what, sent, signature) in [
        ("missing", body.clone(), None),
        ("wrong", body.clone(), Some(sign(b"something else"))),
        ("short", body.clone(), Some("sha256=abcd".to_owned())),
        ("not hex", body.clone(), Some("sha256=zz".to_owned())),
        ("sha1", body.clone(), Some(good.replace("sha256=", "sha1="))),
        ("body changed", tampered, Some(good.clone())),
    ] {
        let mut headers = vec![("x-github-event", "push"), ("x-github-delivery", "d")];
        if let Some(signature) = &signature {
            headers.push(("x-hub-signature-256", signature));
        }
        let response = app.post_raw(PATH, &sent, &headers).await;
        assert_eq!(response.status(), 403, "{what}");
        assert_eq!(response.json()["error"], "invalid_signature", "{what}");
    }
    assert!(events(&app).await.is_empty());
}

#[tokio::test]
#[serial_test::file_serial]
async fn tags_deleted_branches_and_other_actions_are_not_stored() {
    let app = boot().await;
    let zero = "0".repeat(40);
    let mut deleted = push("refs/heads/old", &zero);
    deleted["deleted"] = json!(true);

    for (event, delivery, payload) in [
        ("push", "tag", push("refs/tags/v1.0.0", &"a".repeat(40))),
        ("push", "deleted", deleted),
        ("pull_request", "labeled", pull_request("labeled", Some(7))),
        ("issues", "issue", json!({ "action": "opened" })),
        (
            "installation",
            "install",
            json!({ "action": "created", "installation": { "id": 100 } }),
        ),
    ] {
        let response = deliver(&app, event, delivery, &payload).await;
        assert_eq!(response.status(), 204, "{delivery}: {}", response.text());
    }
    assert!(events(&app).await.is_empty());
}

#[tokio::test]
#[serial_test::file_serial]
async fn pull_requests_record_their_number_action_and_whether_they_come_from_a_fork() {
    let app = boot().await;
    deliver(
        &app,
        "pull_request",
        "same-repo",
        &pull_request("opened", Some(7)),
    )
    .await;
    deliver(
        &app,
        "pull_request",
        "fork",
        &pull_request("synchronize", Some(99)),
    )
    .await;
    deliver(
        &app,
        "pull_request",
        "deleted-fork",
        &pull_request("closed", None),
    )
    .await;

    let recorded = events(&app).await;
    assert_eq!(recorded.len(), 3);
    assert_eq!(recorded[0]["pull_request_number"], 42);
    assert_eq!(recorded[0]["action"], "opened");
    assert_eq!(recorded[0]["branch"], "dark-mode");
    assert_eq!(recorded[0]["commit_message"], "Add a dark mode");
    assert_eq!(recorded[0]["from_fork"], false);
    assert_eq!(recorded[1]["from_fork"], true);
    assert_eq!(
        recorded[2]["from_fork"], true,
        "a deleted fork is still a fork"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_signed_body_that_is_not_json_or_lacks_a_delivery_id_is_a_400() {
    let app = boot().await;
    let body = b"not json";
    let response = app
        .post_raw(
            PATH,
            body,
            &[
                ("x-github-event", "push"),
                ("x-github-delivery", "d"),
                ("x-hub-signature-256", &sign(body)),
            ],
        )
        .await;
    assert_eq!(response.status(), 400);
    assert_eq!(response.json()["error"], "invalid_json");

    let payload = serde_json::to_vec(&push("refs/heads/main", &"a".repeat(40))).unwrap();
    let response = app
        .post_raw(
            PATH,
            &payload,
            &[
                ("x-github-event", "push"),
                ("x-hub-signature-256", &sign(&payload)),
            ],
        )
        .await;
    assert_eq!(response.status(), 400);
    assert_eq!(response.json()["error"], "missing_delivery_id");
}

#[tokio::test]
#[serial_test::file_serial]
async fn without_a_configured_app_the_endpoint_says_so() {
    let app = TestApp::boot().await;
    let response = deliver(&app, "push", "d", &push("refs/heads/main", &"a".repeat(40))).await;
    assert_eq!(response.status(), 503);
    assert_eq!(response.json()["error"], "github_not_configured");
}
