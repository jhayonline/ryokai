//! Reading projects, deployments, revisions and build logs, run as `ryokai_app`.

mod support;

use std::collections::HashSet;

use ryokai_web_ui::backend::services::{Refused, deployments, projects};
use sea_orm::{ConnectionTrait, prelude::Uuid};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const OBSERVER: Uuid = Uuid::from_u128(0x1B);
const STRANGER: Uuid = Uuid::from_u128(0x2A);
const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);
const WEB: Uuid = Uuid::from_u128(0x100);
const API: Uuid = Uuid::from_u128(0x101);
const SECRET_PROJECT: Uuid = Uuid::from_u128(0x102);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);
const API_ENV: Uuid = Uuid::from_u128(0x201);
const THEIR_ENV: Uuid = Uuid::from_u128(0x202);
const REV_1: Uuid = Uuid::from_u128(0x301);
const REV_2: Uuid = Uuid::from_u128(0x302);
const LIVE: Uuid = Uuid::from_u128(0x400);
const THEIR_DEPLOYMENT: Uuid = Uuid::from_u128(0x401);

/// 35 deployments of `web`, 10 of them sharing one timestamp, plus one live
/// deployment with a build log; one deployment of `api`; one in another workspace.
async fn boot() -> support::TestApp {
    let app = support::TestApp::boot().await;
    let digest = |n: u8| {
        format!(
            "sha256:{}",
            format!("{n:x}")
                .repeat(64)
                .chars()
                .take(64)
                .collect::<String>()
        )
    };
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'O'), ('{OBSERVER}', 'v@example.com', 'V'),
                 ('{STRANGER}', 's@example.com', 'S');
             INSERT INTO workspaces (id, name, slug) VALUES
                 ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()),
                 ('{MINE}', '{OBSERVER}', 'observer', now()),
                 ('{THEIRS}', '{STRANGER}', 'owner', now());
             INSERT INTO projects (id, workspace_id, name, slug) VALUES
                 ('{WEB}', '{MINE}', 'web', 'web'), ('{API}', '{MINE}', 'api', 'api'),
                 ('{SECRET_PROJECT}', '{THEIRS}', 'secret', 'secret');
             INSERT INTO git_sources (project_id, workspace_id, provider, installation_id,
                                      repository_id, repository_full_name, default_branch)
                 VALUES ('{WEB}', '{MINE}', 'github', '100', '7', 'northstar/web', 'main');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch,
                                       root_directory, region, hostname)
                 VALUES ('{WEB_ENV}', '{WEB}', '{MINE}', 'production', 'production', 'main', '',
                         'accra-1', 'web-mine.ryokai.test'),
                        ('{API_ENV}', '{API}', '{MINE}', 'production', 'production', 'main', '',
                         'accra-1', ''),
                        ('{THEIR_ENV}', '{SECRET_PROJECT}', '{THEIRS}', 'production', 'production',
                         'main', '', 'accra-1', '');
             WITH profile AS (
                 INSERT INTO runtime_profiles (workspace_id, health_check_path)
                 VALUES ('{MINE}', '/') RETURNING id
             ), artifact AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest, source_commit)
                 VALUES ('{MINE}', '{WEB}', 'registry/web@{d1}', '{d1}', 'aaaaaaa'),
                        ('{MINE}', '{WEB}', 'registry/web@{d2}', '{d2}', 'bbbbbbb')
                 RETURNING id, source_commit
             )
             INSERT INTO revisions (id, workspace_id, environment_id, artifact_id,
                                    runtime_profile_id, version)
                 SELECT CASE a.source_commit WHEN 'aaaaaaa' THEN '{REV_1}'::uuid ELSE '{REV_2}'::uuid END,
                        '{MINE}', '{WEB_ENV}', a.id, (SELECT id FROM profile),
                        CASE a.source_commit WHEN 'aaaaaaa' THEN 1 ELSE 2 END
                 FROM artifact a;
             UPDATE environments SET active_revision_id = '{REV_2}', status = 'running'
                 WHERE id = '{WEB_ENV}';
             INSERT INTO deployments (workspace_id, environment_id, trigger, status,
                                      source_branch, source_commit, source_message,
                                      failure_reason, queued_at)
                 SELECT '{MINE}', '{WEB_ENV}', 'push', 'failed', 'main', lpad(to_hex(n), 40, '0'), 'commit ' || n,
                        'The build failed',
                        CASE WHEN n <= 10 THEN timestamptz '2026-11-01 10:00:00+00'
                             ELSE timestamptz '2026-11-02 00:00:00+00' + n * interval '1 minute' END
                 FROM generate_series(1, 34) AS n;
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, status,
                                      source_branch, source_commit, source_message,
                                      revision_id, queued_at, started_at, finished_at)
                 VALUES ('{LIVE}', '{MINE}', '{WEB_ENV}', 'push', 'live', 'main', '{live_commit}',
                         'Ship it', '{REV_2}', timestamptz '2026-11-03 09:00:00+00',
                         timestamptz '2026-11-03 09:00:05+00',
                         timestamptz '2026-11-03 09:02:00+00');
             INSERT INTO deployments (workspace_id, environment_id, trigger, source_branch)
                 VALUES ('{MINE}', '{API_ENV}', 'manual', 'main');
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, source_branch)
                 VALUES ('{THEIR_DEPLOYMENT}', '{THEIRS}', '{THEIR_ENV}', 'manual', 'main');
             INSERT INTO deployment_log_lines (workspace_id, deployment_id, sequence, stream, message)
                 SELECT '{MINE}', '{LIVE}', n, CASE WHEN n = 0 THEN 'platform' ELSE 'stdout' END::log_stream,
                        'line ' || n
                 FROM generate_series(0, 4) AS n;",
            live_commit = "b".repeat(40),
            d1 = digest(1),
            d2 = digest(2),
        ))
        .await
        .expect("owner should insert fixtures");
    app
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_project_shows_its_repository_status_and_address() {
    let app = boot().await;
    let web = projects::detail(app.app_db(), MINE, OBSERVER, "web")
        .await
        .unwrap()
        .expect("an observer may view a project");
    assert_eq!(web.repository.as_deref(), Some("northstar/web"));
    assert_eq!(web.branch, "main");
    assert_eq!(web.status, "running");
    assert_eq!(
        web.public_url.as_deref(),
        Some("https://web-mine.ryokai.test")
    );
    assert_eq!(web.active_version, Some(2));
    assert!(web.published_at.is_some());

    let api = projects::detail(app.app_db(), MINE, OWNER, "api")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        api.public_url, None,
        "no address before the controller gives one"
    );
    assert_eq!(api.published_at, None);
    assert_eq!(api.repository, None);

    assert_eq!(
        projects::detail(app.app_db(), MINE, OWNER, "secret")
            .await
            .unwrap()
            .unwrap_err(),
        Refused::NotFound
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_deployment_list_pages_without_repeats_and_filters_by_project() {
    let app = boot().await;
    let mut seen = Vec::new();
    let mut before = None;
    loop {
        let page = deployments::list(app.app_db(), MINE, OBSERVER, Some("web"), before)
            .await
            .unwrap()
            .unwrap();
        seen.extend(page.rows);
        match page.next {
            Some(next) => before = Some(next),
            None => break,
        }
    }
    assert_eq!(seen.len(), 35);
    let unique: HashSet<Uuid> = seen.iter().map(|row| row.id).collect();
    assert_eq!(unique.len(), 35);
    assert!(seen.iter().all(|row| row.project_slug == "web"));
    assert_eq!(seen[0].id, LIVE, "newest first");

    let all = deployments::list(app.app_db(), MINE, OWNER, None, None)
        .await
        .unwrap()
        .unwrap();
    assert!(all.rows.iter().any(|row| row.project_slug == "api"));
    assert!(all.rows.iter().all(|row| row.id != THEIR_DEPLOYMENT));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_deployment_carries_its_revision_and_its_log_reads_from_a_cursor() {
    let app = boot().await;
    let detail = deployments::detail(app.app_db(), MINE, OBSERVER, LIVE)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(detail.row.status, "live");
    assert_eq!(detail.revision_version, Some(2));
    assert_eq!(detail.row.message, "Ship it");

    let lines = deployments::log(app.app_db(), MINE, OBSERVER, LIVE, None)
        .await
        .unwrap()
        .unwrap();
    let sequences: Vec<i32> = lines.iter().map(|line| line.sequence).collect();
    assert_eq!(sequences, [0, 1, 2, 3, 4]);
    assert_eq!(lines[0].stream, "platform");
    let rest = deployments::log(app.app_db(), MINE, OBSERVER, LIVE, Some(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        rest.iter().map(|line| line.sequence).collect::<Vec<_>>(),
        [3, 4]
    );

    for refused in [
        deployments::detail(app.app_db(), MINE, OWNER, THEIR_DEPLOYMENT)
            .await
            .unwrap()
            .unwrap_err(),
        deployments::detail(app.app_db(), THEIRS, OWNER, THEIR_DEPLOYMENT)
            .await
            .unwrap()
            .unwrap_err(),
    ] {
        assert_eq!(refused, Refused::NotFound);
    }
    assert!(
        deployments::log(app.app_db(), MINE, OWNER, THEIR_DEPLOYMENT, None)
            .await
            .unwrap()
            .unwrap()
            .is_empty(),
        "another workspace's log reads as empty, never as its lines"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn revisions_are_newest_first_with_the_serving_one_marked() {
    let app = boot().await;
    let revisions = deployments::revisions(app.app_db(), MINE, OBSERVER, WEB_ENV)
        .await
        .unwrap()
        .unwrap();
    let shape: Vec<(i32, bool, Option<&str>)> = revisions
        .iter()
        .map(|r| {
            (
                r.version,
                r.state == deployments::RevisionState::Serving,
                r.commit.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [(2, true, Some("bbbbbbb")), (1, false, Some("aaaaaaa"))]
    );
    assert!(
        deployments::revisions(app.app_db(), MINE, OWNER, THEIR_ENV)
            .await
            .unwrap()
            .unwrap()
            .is_empty()
    );
}
