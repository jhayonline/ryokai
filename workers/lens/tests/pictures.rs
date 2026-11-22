//! `lens` against real Postgres with every migration, connected as `ryokai_lens`,
//! and a fake `capture`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{Json, Router, extract::State, routing::post};
use ryokai_lens::{
    Camera, pass,
    storage::Storage,
    store::{Store, object_key},
};
use sea_orm_migration::{
    MigratorTrait,
    sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, Statement},
};
use serde_json::{Value, json};
use testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;
use uuid::Uuid;

const WORKSPACE: &str = "00000000-0000-0000-0000-00000000000a";
const PROJECT: &str = "00000000-0000-0000-0000-000000000100";
const OTHER_PROJECT: &str = "00000000-0000-0000-0000-000000000101";
const PRODUCTION: &str = "00000000-0000-0000-0000-000000000200";
const PREVIEW: &str = "00000000-0000-0000-0000-000000000201";
const NO_ADDRESS: &str = "00000000-0000-0000-0000-000000000202";
const LIVE: &str = "00000000-0000-0000-0000-000000000400";

struct World {
    _container: ContainerAsync<Postgres>,
    owner: DatabaseConnection,
    lens_url: String,
}

async fn run(owner: &DatabaseConnection, sql: &str) {
    for statement in sql.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        owner
            .execute_raw(Statement::from_string(
                DbBackend::Postgres,
                statement.to_owned(),
            ))
            .await
            .unwrap_or_else(|error| panic!("{statement}: {error}"));
    }
}

async fn world() -> World {
    let container = Postgres::default()
        .with_tag("18-alpine")
        .start()
        .await
        .unwrap();
    let host = container.get_host().await.unwrap();
    let port = container.get_host_port_ipv4(5432).await.unwrap();
    let admin = Database::connect(format!(
        "postgres://postgres:postgres@{host}:{port}/postgres"
    ))
    .await
    .unwrap();
    run(&admin, "CREATE DATABASE ryokai").await;
    let owner = Database::connect(format!("postgres://postgres:postgres@{host}:{port}/ryokai"))
        .await
        .unwrap();
    ryokai_migration::Migrator::up(&owner, None).await.unwrap();
    run(
        &owner,
        &format!(
            "ALTER ROLE ryokai_lens PASSWORD 'lens';
             INSERT INTO workspaces (id, name, slug) VALUES ('{WORKSPACE}', 'Mine', 'mine');
             INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{PROJECT}', '{WORKSPACE}', 'web', 'web'), ('{OTHER_PROJECT}', '{WORKSPACE}', 'api', 'api');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region, hostname)
                 VALUES ('{PRODUCTION}', '{PROJECT}', '{WORKSPACE}', 'production', 'production', 'main', '', 'accra-1', 'web-mine.ryokai.test'),
                        ('{PREVIEW}', '{PROJECT}', '{WORKSPACE}', 'pr-7', 'preview', 'feature', '', 'accra-1', 'pr-7-web-mine.ryokai.test'),
                        ('{NO_ADDRESS}', '{OTHER_PROJECT}', '{WORKSPACE}', 'production', 'production', 'main', '', 'accra-1', '');
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, started_at, finished_at)
                 VALUES ('{LIVE}', '{WORKSPACE}', '{PRODUCTION}', 'push', 'live', 'main', now(), now());
             INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, started_at, finished_at)
                 VALUES ('{WORKSPACE}', '{PREVIEW}', 'push', 'live', 'feature', now(), now()),
                        ('{WORKSPACE}', '{NO_ADDRESS}', 'push', 'live', 'main', now(), now()),
                        ('{WORKSPACE}', '{PRODUCTION}', 'push', 'live', 'main', now() - interval '3 days', now() - interval '3 days'),
                        ('{WORKSPACE}', '{PRODUCTION}', 'push', 'building', 'main', now(), NULL)"
        ),
    )
    .await;
    World {
        _container: container,
        owner,
        lens_url: format!("postgres://ryokai_lens:lens@{host}:{port}/ryokai"),
    }
}

async fn previews(world: &World) -> Vec<Value> {
    world
        .owner
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT to_jsonb(p) AS row FROM site_previews p ORDER BY requested_at".to_owned(),
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get::<Value>("", "row").unwrap())
        .collect()
}

/// A fake `capture` that answers with `answer` and counts requests, recording the
/// last one.
async fn fake_capture(answer: Value) -> (String, Arc<AtomicUsize>, Arc<std::sync::Mutex<Value>>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let last = Arc::new(std::sync::Mutex::new(Value::Null));
    let state = (Arc::clone(&calls), Arc::clone(&last), answer);
    let app = Router::new()
        .route(
            "/v1/pictures",
            post(
                |State((calls, last, answer)): State<(
                    Arc<AtomicUsize>,
                    Arc<std::sync::Mutex<Value>>,
                    Value,
                )>,
                 Json(request): Json<Value>| async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    *last.lock().unwrap() = request;
                    Json(answer)
                },
            ),
        )
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, calls, last)
}

fn storage() -> Storage {
    Storage::new(
        "http://object-storage:8333",
        "ryokai",
        "us-east-1",
        "key",
        "secret",
    )
    .unwrap()
}

#[tokio::test]
async fn a_new_production_release_is_pictured_once() {
    let world = world().await;
    let (capture, calls, last) =
        fake_capture(json!({ "ok": true, "width": 640, "height": 400, "millis": 900 })).await;
    let store = Store::connect(&world.lens_url).await.unwrap();
    let camera = Camera::new(&capture).unwrap();

    assert_eq!(pass(&store, &storage(), &camera).await.unwrap(), 1);
    // A second pass finds nothing new: the release is pictured once.
    assert_eq!(pass(&store, &storage(), &camera).await.unwrap(), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let rows = previews(&world).await;
    assert_eq!(
        rows.len(),
        1,
        "only the recent production release with an address: {rows:?}"
    );
    let row = &rows[0];
    assert_eq!(row["deployment_id"], LIVE);
    assert_eq!(row["status"], "captured");
    let id = Uuid::parse_str(row["id"].as_str().unwrap()).unwrap();
    let key = object_key(Uuid::parse_str(PRODUCTION).unwrap(), id);
    assert_eq!(row["object_key"], key);

    let request = last.lock().unwrap().clone();
    assert_eq!(request["url"], "https://web-mine.ryokai.test/");
    let upload = request["upload_url"].as_str().unwrap();
    assert!(
        upload.starts_with(&format!("http://object-storage:8333/ryokai/{key}?")),
        "{upload}"
    );
    assert!(upload.contains("X-Amz-Expires=120"));
}

#[tokio::test]
async fn a_failed_picture_says_why_and_an_absent_camera_is_named() {
    let world = world().await;
    let store = Store::connect(&world.lens_url).await.unwrap();

    let (capture, _, _) =
        fake_capture(json!({ "ok": false, "millis": 30000, "reason": "The site answered 503" }))
            .await;
    pass(&store, &storage(), &Camera::new(&capture).unwrap())
        .await
        .unwrap();
    assert_eq!(
        previews(&world).await[0]["failure_reason"],
        "The site answered 503"
    );

    run(&world.owner, "DELETE FROM site_previews").await;
    pass(
        &store,
        &storage(),
        &Camera::new("http://127.0.0.1:9").unwrap(),
    )
    .await
    .unwrap();
    let row = &previews(&world).await[0];
    assert_eq!(row["status"], "failed");
    assert_eq!(row["failure_reason"], "The picture service is unavailable");
}

#[tokio::test]
async fn two_workers_never_take_the_same_picture() {
    let world = world().await;
    run(
        &world.owner,
        &format!(
            "INSERT INTO site_previews (workspace_id, environment_id)
             SELECT '{WORKSPACE}', '{PRODUCTION}' FROM generate_series(1, 20)"
        ),
    )
    .await;
    let first = Store::connect(&world.lens_url).await.unwrap();
    let second = Store::connect(&world.lens_url).await.unwrap();

    let mut claimed = Vec::new();
    loop {
        let (a, b) = tokio::join!(first.claim(), second.claim());
        let (a, b) = (a.unwrap(), b.unwrap());
        if a.is_none() && b.is_none() {
            break;
        }
        claimed.extend(a.into_iter().chain(b).map(|c| c.id));
    }
    let unique: std::collections::HashSet<_> = claimed.iter().collect();
    assert_eq!(claimed.len(), 20);
    assert_eq!(unique.len(), 20);
}

#[tokio::test]
async fn a_picture_abandoned_mid_capture_goes_back_in_the_queue() {
    let world = world().await;
    run(
        &world.owner,
        &format!(
            "INSERT INTO site_previews (workspace_id, environment_id, status, started_at)
             VALUES ('{WORKSPACE}', '{PRODUCTION}', 'capturing', now() - interval '5 minutes'),
                    ('{WORKSPACE}', '{PRODUCTION}', 'capturing', now())"
        ),
    )
    .await;
    let store = Store::connect(&world.lens_url).await.unwrap();
    assert_eq!(
        store.requeue_abandoned().await.unwrap(),
        1,
        "only the stale one"
    );
}
