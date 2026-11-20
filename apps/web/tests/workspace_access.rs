//! Resolving a user's access to a workspace by slug, run as `ryokai_app`.

mod support;

use ryokai_web_ui::backend::{
    auth::rbac::Capability, models::enums::MemberRole, services::workspaces,
};
use sea_orm::{ConnectionTrait, prelude::Uuid};

const USER: Uuid = Uuid::from_u128(0x1A);
const OTHER: Uuid = Uuid::from_u128(0x2B);

async fn boot() -> support::TestApp {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{USER}', 'a@example.com', 'A'), ('{OTHER}', 'b@example.com', 'B');
             INSERT INTO workspaces (id, name, slug) VALUES
                 ('00000000-0000-0000-0000-00000000000a', 'Mine', 'mine'),
                 ('00000000-0000-0000-0000-00000000000b', 'Theirs', 'theirs'),
                 ('00000000-0000-0000-0000-00000000000c', 'Invited', 'invited');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('00000000-0000-0000-0000-00000000000a', '{USER}', 'engineer', now()),
                 ('00000000-0000-0000-0000-00000000000b', '{OTHER}', 'owner', now()),
                 ('00000000-0000-0000-0000-00000000000c', '{USER}', 'observer', NULL);"
        ))
        .await
        .expect("owner should insert fixtures");
    app
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_member_gets_their_role_and_its_capabilities() {
    let app = boot().await;
    let access = workspaces::access(app.app_db(), USER, "mine")
        .await
        .unwrap()
        .expect("a member should have access");
    assert_eq!(access.workspace.role, MemberRole::Engineer);
    assert!(access.can(Capability::EnvironmentDeploy));
    assert!(!access.can(Capability::SecretWrite));
    assert!(access.capabilities.contains(&Capability::SecretRead));
}

#[tokio::test]
#[serial_test::file_serial]
async fn someone_elses_workspace_looks_exactly_like_a_missing_one() {
    let app = boot().await;
    for slug in ["theirs", "does-not-exist", "invited"] {
        assert!(
            workspaces::access(app.app_db(), USER, slug)
                .await
                .unwrap()
                .is_none(),
            "{slug}"
        );
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_workspace_list_holds_only_joined_workspaces() {
    let app = boot().await;
    let joined = workspaces::list_for(app.app_db(), USER).await.unwrap();
    let slugs: Vec<&str> = joined.iter().map(|w| w.slug.as_str()).collect();
    assert_eq!(slugs, ["mine"]);
}
