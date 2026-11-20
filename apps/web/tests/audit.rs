//! Audit log writes, run as `ryokai_app`.

mod support;

use ryokai_web_ui::backend::{
    db::{Scope, scope},
    services::{
        RequestContext,
        audit::{self, AuditAction, AuditEntry, UserEvent},
    },
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use serde_json::json;

const WORKSPACE_A: Uuid = Uuid::from_u128(0xA);
const WORKSPACE_B: Uuid = Uuid::from_u128(0xB);
const USER: Uuid = Uuid::from_u128(0x1A);

async fn boot() -> support::TestApp {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO workspaces (id, name, slug) VALUES
                 ('{WORKSPACE_A}', 'Alpha', 'alpha'), ('{WORKSPACE_B}', 'Bravo', 'bravo');
             INSERT INTO users (id, email, name) VALUES ('{USER}', 'a@example.com', 'A');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{WORKSPACE_A}', '{USER}', 'owner', now()),
                 ('{WORKSPACE_B}', '{USER}', 'engineer', NULL);"
        ))
        .await
        .expect("owner should insert fixtures");
    app
}

async fn owner_count(app: &support::TestApp, filter: &str) -> i64 {
    app.owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT count(*) FROM audit_log_entries WHERE {filter}"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index::<i64>(0)
        .unwrap()
}

fn entry(workspace_id: Uuid) -> AuditEntry {
    AuditEntry {
        workspace_id,
        actor_user_id: Some(USER),
        action: AuditAction::WorkspaceUpdated,
        subject_type: "Workspace",
        subject_id: Some(workspace_id),
        before: Some(json!({"name": "Alpha"})),
        after: Some(json!({"name": "Alpha Co", "token": "should-never-be-stored"})),
        request: Some(RequestContext {
            ip_address: Some("198.51.100.4".to_owned()),
            user_agent: Some("tests".to_owned()),
        }),
    }
}

#[test]
fn redaction_reaches_every_level_of_nesting() {
    let redacted = audit::redact(json!({
        "name": "kept",
        "password": "hunter2hunter2",
        "nested": {"refreshToken": "x", "items": [{"secret": "y", "label": "kept"}]},
        "token_hash": "z",
    }));
    assert_eq!(
        redacted,
        json!({
            "name": "kept",
            "password": "[redacted]",
            "nested": {"refreshToken": "[redacted]", "items": [{"secret": "[redacted]", "label": "kept"}]},
            "token_hash": "[redacted]",
        })
    );
}

#[test]
fn every_action_satisfies_the_database_naming_rule() {
    for action in AuditAction::ALL {
        let name = action.as_str();
        let (subject, verb) = name.split_once('.').expect("dotted");
        assert!(
            !subject.is_empty()
                && !verb.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c == '.')
                && name.matches('.').count() == 1,
            "{name}"
        );
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_entry_commits_with_its_transaction_and_is_redacted() {
    let app = boot().await;
    let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_A, USER))
        .await
        .unwrap();
    audit::record(&tx, entry(WORKSPACE_A)).await.unwrap();
    tx.commit().await.unwrap();

    assert_eq!(
        owner_count(
            &app,
            "action = 'workspace.updated'
             AND after->>'token' = '[redacted]'
             AND after->>'name' = 'Alpha Co'
             AND ip_address = '198.51.100.4'"
        )
        .await,
        1
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_entry_in_a_rolled_back_transaction_never_exists() {
    let app = boot().await;
    {
        let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_A, USER))
            .await
            .unwrap();
        audit::record(&tx, entry(WORKSPACE_A)).await.unwrap();
    }
    assert_eq!(owner_count(&app, "true").await, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_entry_cannot_be_written_into_another_workspace() {
    let app = boot().await;
    let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_A, USER))
        .await
        .unwrap();
    let error = audit::record(&tx, entry(WORKSPACE_B))
        .await
        .expect_err("writing into another workspace must fail");
    assert!(error.to_string().contains("row-level security"), "{error}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_application_role_can_neither_change_nor_delete_entries() {
    let app = boot().await;
    let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_A, USER))
        .await
        .unwrap();
    audit::record(&tx, entry(WORKSPACE_A)).await.unwrap();
    tx.commit().await.unwrap();

    for statement in [
        "UPDATE audit_log_entries SET action = 'workspace.deleted'",
        "DELETE FROM audit_log_entries",
    ] {
        let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_A, USER))
            .await
            .unwrap();
        let error = tx
            .conn()
            .execute_unprepared(statement)
            .await
            .expect_err("the audit log is append-only");
        assert!(error.to_string().contains("permission denied"), "{error}");
    }
    assert_eq!(owner_count(&app, "action = 'workspace.updated'").await, 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn another_workspace_cannot_read_an_entry() {
    let app = boot().await;
    let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_A, USER))
        .await
        .unwrap();
    audit::record(&tx, entry(WORKSPACE_A)).await.unwrap();
    tx.commit().await.unwrap();

    let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_B, USER))
        .await
        .unwrap();
    let visible = tx
        .conn()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT count(*) FROM audit_log_entries".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index::<i64>(0)
        .unwrap();
    assert_eq!(visible, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_user_event_is_recorded_in_every_workspace_they_belong_to() {
    let app = boot().await;
    let tx = scope::begin(app.app_db(), Scope::none()).await.unwrap();
    let written = audit::record_across_user_workspaces(
        &tx,
        USER,
        UserEvent {
            action: AuditAction::PasswordReset,
            request: None,
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    assert_eq!(written, 2);
    for workspace in [WORKSPACE_A, WORKSPACE_B] {
        assert_eq!(
            owner_count(
                &app,
                &format!(
                    "workspace_id = '{workspace}' AND action = 'password.reset'
                     AND actor_user_id = '{USER}' AND subject_type = 'User'
                     AND subject_id = '{USER}'"
                )
            )
            .await,
            1
        );
    }
}
