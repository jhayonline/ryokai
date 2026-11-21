//! Reading the audit log and the project list, run as `ryokai_app`.

mod support;

use std::collections::HashSet;

use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    services::{Refused, audit, projects},
};
use sea_orm::{ConnectionTrait, prelude::Uuid};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const MAINTAINER: Uuid = Uuid::from_u128(0x1B);
const ENGINEER: Uuid = Uuid::from_u128(0x1C);
const OBSERVER: Uuid = Uuid::from_u128(0x1D);
const STRANGER: Uuid = Uuid::from_u128(0x2A);
const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);
const THEIR_ENTRY: Uuid = Uuid::from_u128(0xB0B);

/// 60 entries sharing one timestamp, 60 at distinct times, and one carrying a token,
/// in `MINE`; 5 in `THEIRS`.
const MINE_ENTRIES: usize = 121;

async fn boot() -> support::TestApp {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'Ama'), ('{MAINTAINER}', 'm@example.com', 'M'),
                 ('{ENGINEER}', 'e@example.com', 'E'), ('{OBSERVER}', 'v@example.com', 'V'),
                 ('{STRANGER}', 's@example.com', 'S');
             INSERT INTO workspaces (id, name, slug) VALUES
                 ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()),
                 ('{MINE}', '{MAINTAINER}', 'maintainer', now()),
                 ('{MINE}', '{ENGINEER}', 'engineer', now()),
                 ('{MINE}', '{OBSERVER}', 'observer', now()),
                 ('{THEIRS}', '{STRANGER}', 'owner', now());
             INSERT INTO audit_log_entries (workspace_id, actor_user_id, action, subject_type, created_at)
                 SELECT '{MINE}', '{OWNER}', 'workspace.updated', 'Workspace',
                        timestamptz '2026-01-01 12:00:00+00'
                 FROM generate_series(1, 60);
             INSERT INTO audit_log_entries (workspace_id, actor_user_id, action, subject_type, created_at)
                 SELECT '{MINE}', NULL, 'workspace.updated', 'Workspace',
                        timestamptz '2026-01-02 00:00:00+00' + n * interval '1 minute'
                 FROM generate_series(1, 60) AS n;
             INSERT INTO audit_log_entries (workspace_id, actor_user_id, action, subject_type, after, created_at)
                 VALUES ('{MINE}', '{OWNER}', 'member.invited', 'Member',
                         '{{\"email\": \"x@example.com\", \"token\": \"plaintext\"}}', now());
             INSERT INTO audit_log_entries (id, workspace_id, actor_user_id, action, subject_type, created_at)
                 VALUES ('{THEIR_ENTRY}', '{THEIRS}', '{STRANGER}', 'workspace.updated', 'Workspace', now());
             INSERT INTO audit_log_entries (workspace_id, actor_user_id, action, subject_type)
                 SELECT '{THEIRS}', '{STRANGER}', 'workspace.updated', 'Workspace'
                 FROM generate_series(1, 4);"
        ))
        .await
        .expect("owner should insert fixtures");
    app
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_audit_log_is_for_maintainers_and_members_only() {
    let app = boot().await;
    let db = app.app_db();
    assert_eq!(
        audit::page(db, MINE, ENGINEER, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::Forbidden(Capability::AuditRead)
    );
    assert_eq!(
        audit::page(db, MINE, STRANGER, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::NotFound
    );
    assert!(
        audit::page(db, MINE, MAINTAINER, None)
            .await
            .unwrap()
            .is_ok()
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn paging_walks_every_entry_once_newest_first() {
    let app = boot().await;
    let mut seen = Vec::new();
    let mut sizes = Vec::new();
    let mut before = None;
    loop {
        let page = audit::page(app.app_db(), MINE, MAINTAINER, before)
            .await
            .unwrap()
            .unwrap();
        sizes.push(page.entries.len());
        seen.extend(page.entries);
        match page.next {
            Some(next) => before = Some(next),
            None => break,
        }
    }

    assert_eq!(sizes, [50, 50, 21]);
    assert_eq!(seen.len(), MINE_ENTRIES);
    let unique: HashSet<Uuid> = seen.iter().map(|entry| entry.id).collect();
    assert_eq!(unique.len(), MINE_ENTRIES, "an entry repeated across pages");
    assert!(
        seen.windows(2)
            .all(|pair| (pair[0].created_at, pair[0].id) > (pair[1].created_at, pair[1].id)),
        "pages must be strictly newest first"
    );
    assert_eq!(seen[0].action, "member.invited");
    assert_eq!(seen[0].actor_name.as_deref(), Some("Ama"));
    assert!(seen.iter().any(|entry| entry.actor_email.is_none()));
}

#[tokio::test]
#[serial_test::file_serial]
async fn another_workspaces_entries_never_appear() {
    let app = boot().await;
    let first = audit::page(app.app_db(), MINE, OWNER, None)
        .await
        .unwrap()
        .unwrap();
    assert!(first.entries.iter().all(|entry| entry.id != THEIR_ENTRY));

    let steered = audit::page(app.app_db(), MINE, OWNER, Some(THEIR_ENTRY))
        .await
        .unwrap()
        .unwrap();
    assert!(steered.entries.is_empty());
    assert_eq!(steered.next, None);
}

#[tokio::test]
#[serial_test::file_serial]
async fn sensitive_values_are_redacted_on_the_way_out() {
    let app = boot().await;
    let page = audit::page(app.app_db(), MINE, OWNER, None)
        .await
        .unwrap()
        .unwrap();
    let after = page.entries[0].after.clone().unwrap();
    assert_eq!(after["token"], "[redacted]");
    assert_eq!(after["email"], "x@example.com");
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_project_list_starts_empty_and_skips_deleted_and_foreign_projects() {
    let app = boot().await;
    let db = app.app_db();
    assert!(
        projects::list(db, MINE, OBSERVER)
            .await
            .unwrap()
            .unwrap()
            .is_empty()
    );

    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO projects (workspace_id, name, slug, deleted_at) VALUES
                 ('{MINE}', 'web', 'web', NULL),
                 ('{MINE}', 'Api', 'api', NULL),
                 ('{MINE}', 'old', 'old', now()),
                 ('{THEIRS}', 'secret', 'secret', NULL);"
        ))
        .await
        .unwrap();

    let names: Vec<String> = projects::list(db, MINE, OBSERVER)
        .await
        .unwrap()
        .unwrap()
        .into_iter()
        .map(|project| project.name)
        .collect();
    assert_eq!(names, ["Api", "web"]);
    assert_eq!(
        projects::list(db, THEIRS, OWNER)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::NotFound
    );
}
