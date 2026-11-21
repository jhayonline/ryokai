//! Listing members, changing roles and removing members, run as `ryokai_app`.

mod support;

use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    models::enums::MemberRole,
    services::{Refused, memberships},
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait, prelude::Uuid};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const MAINTAINER: Uuid = Uuid::from_u128(0x1B);
const ENGINEER: Uuid = Uuid::from_u128(0x1C);
const OBSERVER: Uuid = Uuid::from_u128(0x1D);
const PENDING: Uuid = Uuid::from_u128(0x1E);
const STRANGER: Uuid = Uuid::from_u128(0x2A);
const FIRST: Uuid = Uuid::from_u128(0x3A);
const SECOND: Uuid = Uuid::from_u128(0x3B);

const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);
const SHARED: Uuid = Uuid::from_u128(0xC);

const OWNER_M: Uuid = Uuid::from_u128(0x101);
const MAINTAINER_M: Uuid = Uuid::from_u128(0x102);
const ENGINEER_M: Uuid = Uuid::from_u128(0x103);
const OBSERVER_M: Uuid = Uuid::from_u128(0x104);
const PENDING_M: Uuid = Uuid::from_u128(0x105);
const STRANGER_M: Uuid = Uuid::from_u128(0x201);
const FIRST_M: Uuid = Uuid::from_u128(0x301);
const SECOND_M: Uuid = Uuid::from_u128(0x302);

async fn boot() -> support::TestApp {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'O'), ('{MAINTAINER}', 'm@example.com', 'M'),
                 ('{ENGINEER}', 'e@example.com', 'E'), ('{OBSERVER}', 'v@example.com', 'V'),
                 ('{PENDING}', 'p@example.com', 'P'), ('{STRANGER}', 's@example.com', 'S'),
                 ('{FIRST}', 'f@example.com', 'F'), ('{SECOND}', 'n@example.com', 'N');
             INSERT INTO workspaces (id, name, slug) VALUES
                 ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs'),
                 ('{SHARED}', 'Shared', 'shared');
             INSERT INTO members (id, workspace_id, user_id, role, accepted_at) VALUES
                 ('{OWNER_M}', '{MINE}', '{OWNER}', 'owner', now()),
                 ('{MAINTAINER_M}', '{MINE}', '{MAINTAINER}', 'maintainer', now()),
                 ('{ENGINEER_M}', '{MINE}', '{ENGINEER}', 'engineer', now()),
                 ('{OBSERVER_M}', '{MINE}', '{OBSERVER}', 'observer', now()),
                 ('{PENDING_M}', '{MINE}', '{PENDING}', 'owner', NULL),
                 ('{STRANGER_M}', '{THEIRS}', '{STRANGER}', 'owner', now()),
                 ('{FIRST_M}', '{SHARED}', '{FIRST}', 'owner', now()),
                 ('{SECOND_M}', '{SHARED}', '{SECOND}', 'owner', now());"
        ))
        .await
        .expect("owner should insert fixtures");
    app
}

async fn role_of(app: &support::TestApp, member: Uuid) -> Option<String> {
    app.owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT role::text AS role FROM members WHERE id = '{member}'"),
        ))
        .await
        .unwrap()
        .map(|row| row.try_get("", "role").unwrap())
}

async fn audited(app: &support::TestApp, action: &str) -> i64 {
    app.owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT count(*) FROM audit_log_entries WHERE action = '{action}'"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_observer_sees_everyone_owners_first_with_invitations_marked() {
    let app = boot().await;
    let members = memberships::list(app.app_db(), MINE, OBSERVER)
        .await
        .unwrap()
        .expect("an observer may list members");

    let emails: Vec<&str> = members.iter().map(|m| m.email.as_str()).collect();
    assert_eq!(
        emails,
        [
            "o@example.com",
            "p@example.com",
            "m@example.com",
            "e@example.com",
            "v@example.com"
        ]
    );
    let pending = members.iter().find(|m| m.user_id == PENDING).unwrap();
    assert!(pending.accepted_at.is_none());
    assert!(!members.iter().any(|m| m.user_id == STRANGER));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_stranger_cannot_list_another_workspace() {
    let app = boot().await;
    let refused = memberships::list(app.app_db(), THEIRS, OWNER)
        .await
        .unwrap()
        .expect_err("a non-member may not list");
    assert_eq!(refused, Refused::NotFound);
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_observer_changes_and_removes_nothing() {
    let app = boot().await;
    let db = app.app_db();
    assert_eq!(
        memberships::change_role(db, MINE, OBSERVER, ENGINEER_M, MemberRole::Observer, None)
            .await
            .unwrap(),
        Err(Refused::Forbidden(Capability::MemberChangeRole))
    );
    assert_eq!(
        memberships::remove(db, MINE, OBSERVER, ENGINEER_M, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::Forbidden(Capability::MemberRemove)
    );
    assert_eq!(role_of(&app, ENGINEER_M).await.as_deref(), Some("engineer"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_maintainer_cannot_mint_or_touch_an_owner() {
    let app = boot().await;
    let db = app.app_db();
    assert_eq!(
        memberships::change_role(db, MINE, MAINTAINER, ENGINEER_M, MemberRole::Owner, None)
            .await
            .unwrap(),
        Err(Refused::CannotGrant(MemberRole::Owner))
    );
    assert_eq!(
        memberships::change_role(db, MINE, MAINTAINER, OWNER_M, MemberRole::Engineer, None)
            .await
            .unwrap(),
        Err(Refused::OutranksYou(MemberRole::Owner))
    );
    assert_eq!(
        memberships::remove(db, MINE, MAINTAINER, OWNER_M, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::OutranksYou(MemberRole::Owner)
    );
    assert_eq!(role_of(&app, OWNER_M).await.as_deref(), Some("owner"));
    assert_eq!(audited(&app, "member.role_changed").await, 0);
    assert_eq!(audited(&app, "member.removed").await, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_maintainer_changes_roles_up_to_their_own_and_it_is_audited() {
    let app = boot().await;
    memberships::change_role(
        app.app_db(),
        MINE,
        MAINTAINER,
        ENGINEER_M,
        MemberRole::Maintainer,
        None,
    )
    .await
    .unwrap()
    .expect("a maintainer may promote to maintainer");
    assert_eq!(
        role_of(&app, ENGINEER_M).await.as_deref(),
        Some("maintainer")
    );

    let row = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT subject_id, before->>'role' AS was, after->>'role' AS now
             FROM audit_log_entries WHERE action = 'member.role_changed'",
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.try_get::<Uuid>("", "subject_id").unwrap(), ENGINEER_M);
    assert_eq!(row.try_get::<String>("", "was").unwrap(), "engineer");
    assert_eq!(row.try_get::<String>("", "now").unwrap(), "maintainer");
}

#[tokio::test]
#[serial_test::file_serial]
async fn nobody_changes_their_own_role() {
    let app = boot().await;
    assert_eq!(
        memberships::change_role(
            app.app_db(),
            MINE,
            OWNER,
            OWNER_M,
            MemberRole::Engineer,
            None
        )
        .await
        .unwrap(),
        Err(Refused::OwnRole)
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_last_accepted_owner_cannot_leave_and_a_pending_one_does_not_count() {
    let app = boot().await;
    assert_eq!(
        memberships::remove(app.app_db(), MINE, OWNER, OWNER_M, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::LastOwner
    );
    assert_eq!(role_of(&app, OWNER_M).await.as_deref(), Some("owner"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn with_two_owners_one_may_leave() {
    let app = boot().await;
    let removed = memberships::remove(app.app_db(), SHARED, FIRST, FIRST_M, None)
        .await
        .unwrap()
        .expect("one of two owners may leave");
    assert_eq!(removed.user_id, FIRST);
    assert!(removed.was_self);
    assert_eq!(role_of(&app, FIRST_M).await, None);
    assert_eq!(audited(&app, "member.removed").await, 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn two_owners_demoting_each_other_at_once_leave_one_owner() {
    let app = boot().await;

    // Hold every member row of the workspace so both changes are in flight before
    // either can finish. Without this the two transactions are short enough to run
    // one after the other, and the test passes whether or not the service locks.
    let blocker = app.owner().begin().await.unwrap();
    blocker
        .execute_unprepared(&format!(
            "SELECT id FROM members WHERE workspace_id = '{SHARED}' FOR UPDATE"
        ))
        .await
        .unwrap();

    let first = tokio::spawn({
        let db = app.app_db().clone();
        async move {
            memberships::change_role(&db, SHARED, FIRST, SECOND_M, MemberRole::Engineer, None).await
        }
    });
    let second = tokio::spawn({
        let db = app.app_db().clone();
        async move {
            memberships::change_role(&db, SHARED, SECOND, FIRST_M, MemberRole::Engineer, None).await
        }
    });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    blocker.rollback().await.unwrap();
    let (first, second) = (first.await.unwrap(), second.await.unwrap());

    let outcomes = [first.unwrap(), second.unwrap()];
    assert_eq!(
        outcomes.iter().filter(|outcome| outcome.is_ok()).count(),
        1,
        "{outcomes:?}"
    );

    let owners: i64 = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!(
                "SELECT count(*) FROM members WHERE workspace_id = '{SHARED}' AND role = 'owner'"
            ),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap();
    assert_eq!(owners, 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_member_of_another_workspace_is_not_found() {
    let app = boot().await;
    let db = app.app_db();
    assert_eq!(
        memberships::change_role(db, MINE, OWNER, STRANGER_M, MemberRole::Observer, None)
            .await
            .unwrap(),
        Err(Refused::NotFound)
    );
    assert_eq!(
        memberships::remove(db, MINE, OWNER, STRANGER_M, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::NotFound
    );
    assert_eq!(role_of(&app, STRANGER_M).await.as_deref(), Some("owner"));
}
