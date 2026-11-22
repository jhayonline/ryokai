//! Log stream tokens: the format `relay` verifies, and who may get one.

mod support;

use chrono::{TimeZone, Utc};
use ryokai_web_ui::backend::services::{
    Refused,
    log_streams::{self, StreamScope},
};
use sea_orm::{ConnectionTrait, prelude::Uuid};

/// The token `workers/relay/src/token.rs` pins as `MINTED_BY_THE_API`, signed with
/// 32 bytes of `9` for build `1111…` in workspace `2222…`, expiring at 1_800_000_000.
const MINTED_BY_THE_API: &str = "v1.eyJrIjoiYnVpbGQiLCJpIjoiMTExMTExMTEtMTExMS00MTExLTgxMTEtMTExMTExMTExMTExIiwidyI6IjIyMjIyMjIyLTIyMjItNDIyMi04MjIyLTIyMjIyMjIyMjIyMiIsImUiOjE4MDAwMDAwMDB9.HVXv4p-hWWbRhB8nVFiUwydRcaY18H5tAdpvyPj-y6A";

#[test]
fn a_minted_token_is_byte_for_byte_the_one_relay_accepts() {
    let key = log_streams::key_from_secret(&base64_of(&[9u8; 32])).unwrap();
    let token = log_streams::mint(
        &key,
        StreamScope::Build,
        Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
        Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
        1_800_000_000,
    );
    assert_eq!(token, MINTED_BY_THE_API);
}

fn base64_of(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

const OBSERVER: Uuid = Uuid::from_u128(0x1B);
const STRANGER: Uuid = Uuid::from_u128(0x2A);
const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);
const ENV: Uuid = Uuid::from_u128(0x200);
const THEIR_ENV: Uuid = Uuid::from_u128(0x201);
const DEPLOYMENT: Uuid = Uuid::from_u128(0x400);

async fn boot() -> support::TestApp {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OBSERVER}', 'v@example.com', 'V'), ('{STRANGER}', 's@example.com', 'S');
             INSERT INTO workspaces (id, name, slug) VALUES ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OBSERVER}', 'observer', now()), ('{THEIRS}', '{STRANGER}', 'owner', now());
             INSERT INTO projects (id, workspace_id, name, slug) VALUES
                 ('{ENV}', '{MINE}', 'web', 'web'), ('{THEIR_ENV}', '{THEIRS}', 'web', 'web');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{ENV}', '{ENV}', '{MINE}', 'production', 'production', 'main', '', 'accra-1'),
                        ('{THEIR_ENV}', '{THEIR_ENV}', '{THEIRS}', 'production', 'production', 'main', '', 'accra-1');
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, source_branch)
                 VALUES ('{DEPLOYMENT}', '{MINE}', '{ENV}', 'manual', 'main');"
        ))
        .await
        .unwrap();
    app
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_viewer_gets_a_five_minute_url_for_one_resource() {
    let app = boot().await;
    let key = [7u8; 32];
    let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();

    let build = log_streams::open(
        app.app_db(),
        &key,
        "http://relay.test/",
        MINE,
        OBSERVER,
        StreamScope::Build,
        DEPLOYMENT,
        now,
    )
    .await
    .unwrap()
    .expect("an observer may watch a build");
    let expected = log_streams::mint(&key, StreamScope::Build, DEPLOYMENT, MINE, 1_700_000_300);
    assert_eq!(
        build.url,
        format!("http://relay.test/v1/builds/{DEPLOYMENT}/log?token={expected}")
    );
    assert_eq!(build.expires_at.timestamp(), 1_700_000_300);

    let runtime = log_streams::open(
        app.app_db(),
        &key,
        "http://relay.test",
        MINE,
        OBSERVER,
        StreamScope::Environment,
        ENV,
        now,
    )
    .await
    .unwrap()
    .unwrap();
    assert!(runtime.url.starts_with(&format!(
        "http://relay.test/v1/environments/{ENV}/log?token=v1."
    )));
}

#[tokio::test]
#[serial_test::file_serial]
async fn nobody_gets_a_token_for_another_workspace() {
    let app = boot().await;
    let key = [7u8; 32];
    let now = Utc::now();
    for (workspace, actor, subject) in [
        (MINE, OBSERVER, THEIR_ENV),
        (THEIRS, OBSERVER, THEIR_ENV),
        (MINE, STRANGER, ENV),
    ] {
        assert_eq!(
            log_streams::open(
                app.app_db(),
                &key,
                "http://relay.test",
                workspace,
                actor,
                StreamScope::Environment,
                subject,
                now
            )
            .await
            .unwrap()
            .unwrap_err(),
            Refused::NotFound,
            "{workspace} {actor} {subject}"
        );
    }
}
