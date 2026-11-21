//! Inviting people to a workspace, run as `ryokai_app` with Valkey for rate limits.

mod support;

use ryokai_web_ui::backend::{
    auth::{extract::CurrentUser, rbac::Capability},
    flows::{self, InvitationSent, WorkspaceRefusal},
    models::enums::MemberRole,
    services::{
        Refused, RequestContext, accounts, memberships,
        verification::{self, PasswordReset},
        workspaces,
    },
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const MAINTAINER: Uuid = Uuid::from_u128(0x1B);
const ENGINEER: Uuid = Uuid::from_u128(0x1C);
const EXISTING: Uuid = Uuid::from_u128(0x2A);
const MINE: Uuid = Uuid::from_u128(0xA);
const PASSWORD: &str = "a perfectly long password";

async fn boot() -> support::TestApp {
    let app = support::TestApp::boot_with_valkey().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'Ama Owner'),
                 ('{MAINTAINER}', 'm@example.com', 'M'),
                 ('{ENGINEER}', 'e@example.com', 'E'),
                 ('{EXISTING}', 'existing@example.com', 'Kojo');
             INSERT INTO user_credentials (user_id, password_hash)
                 VALUES ('{EXISTING}', 'not-a-real-hash');
             INSERT INTO workspaces (id, name, slug) VALUES ('{MINE}', 'Northstar', 'northstar');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()),
                 ('{MINE}', '{MAINTAINER}', 'maintainer', now()),
                 ('{MINE}', '{ENGINEER}', 'engineer', now());"
        ))
        .await
        .expect("owner should insert fixtures");
    app
}

fn actor(user_id: Uuid, name: &str) -> CurrentUser {
    CurrentUser {
        user_id,
        session_id: Uuid::nil(),
        email: String::new(),
        name: name.to_owned(),
        email_verified: true,
    }
}

async fn invite(
    app: &support::TestApp,
    by: Uuid,
    email: &str,
    role: MemberRole,
) -> Result<InvitationSent, WorkspaceRefusal> {
    flows::invite_member(
        app.ctx(),
        MINE,
        &actor(by, "Ama Owner"),
        email,
        role,
        RequestContext::default(),
    )
    .await
    .unwrap()
}

async fn count(app: &support::TestApp, sql: &str) -> i64 {
    app.owner()
        .query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap()
}

fn token_in(message: &str) -> String {
    let start = message
        .find("/accept-invitation?token=")
        .expect("the mail should carry an invitation link")
        + "/accept-invitation?token=".len();
    message[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_new_address_gets_an_inert_account_until_the_link_is_used() {
    let app = boot().await;
    let sent = invite(&app, OWNER, "new@example.com", MemberRole::Engineer)
        .await
        .expect("an owner may invite");
    assert!(sent.pending);

    let user: Uuid = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT id FROM users WHERE email = 'new@example.com'",
        ))
        .await
        .unwrap()
        .expect("a shell user should exist")
        .try_get("", "id")
        .unwrap();
    assert_eq!(
        count(
            &app,
            &format!("SELECT count(*) FROM user_credentials WHERE user_id = '{user}'")
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &app,
            &format!(
                "SELECT count(*) FROM members WHERE user_id = '{user}' AND accepted_at IS NULL"
            )
        )
        .await,
        1
    );
    assert_eq!(
        count(&app, &format!("SELECT count(*) FROM password_reset_tokens WHERE user_id = '{user}' AND expires_at > now() + interval '6 days'")).await,
        1
    );

    let mail = app.delivered_mail();
    assert_eq!(mail.len(), 1);
    assert!(mail[0].contains("To: new@example.com"), "{}", mail[0]);
    assert!(mail[0].contains("Ama Owner invited you"), "{}", mail[0]);
    let token = token_in(&mail[0]);

    // Inert: no password to sign in with, and no access to the workspace.
    assert!(
        accounts::verify_credentials(app.app_db(), "new@example.com", PASSWORD)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        workspaces::access(app.app_db(), user, "northstar")
            .await
            .unwrap()
            .is_none()
    );

    let reset = verification::reset_password(
        app.app_db(),
        &token,
        PASSWORD.to_owned(),
        RequestContext::default(),
    )
    .await
    .unwrap();
    assert!(
        matches!(
            reset,
            PasswordReset::Reset {
                memberships_accepted: 1,
                ..
            }
        ),
        "{reset:?}"
    );

    let access = workspaces::access(app.app_db(), user, "northstar")
        .await
        .unwrap()
        .expect("accepting should grant access");
    assert_eq!(access.workspace.role, MemberRole::Engineer);

    // The password chosen through the invitation is the one that signs in, and the
    // address counts as confirmed because the link arrived by email.
    let signed_in = accounts::verify_credentials(app.app_db(), "new@example.com", PASSWORD)
        .await
        .unwrap()
        .expect("the invited person should sign in with the password they chose");
    assert_eq!(signed_in.user_id, user);
    assert!(signed_in.email_verified);
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_existing_account_is_added_at_once_and_told_so() {
    let app = boot().await;
    let sent = invite(&app, OWNER, "  Existing@Example.COM ", MemberRole::Observer)
        .await
        .expect("an owner may add an existing account");
    assert!(!sent.pending);
    assert_eq!(sent.email, "existing@example.com");

    assert!(
        workspaces::access(app.app_db(), EXISTING, "northstar")
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        count(
            &app,
            &format!("SELECT count(*) FROM password_reset_tokens WHERE user_id = '{EXISTING}'")
        )
        .await,
        0
    );
    let mail = app.delivered_mail();
    assert_eq!(mail.len(), 1);
    assert!(mail[0].contains("added you"), "{}", mail[0]);
    assert!(mail[0].contains("/northstar"), "{}", mail[0]);
    assert!(!mail[0].contains("token="), "{}", mail[0]);

    let row = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT after::text AS after FROM audit_log_entries WHERE action = 'member.invited'",
        ))
        .await
        .unwrap()
        .expect("the invitation should be audited");
    let after: String = row.try_get("", "after").unwrap();
    assert!(
        after.contains("existing@example.com") && after.contains("observer"),
        "{after}"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn someone_already_here_is_not_invited_twice() {
    let app = boot().await;
    invite(&app, OWNER, "new@example.com", MemberRole::Engineer)
        .await
        .unwrap();
    for email in ["new@example.com", "e@example.com"] {
        assert_eq!(
            invite(&app, OWNER, email, MemberRole::Engineer).await,
            Err(WorkspaceRefusal::Refused(Refused::AlreadyMember)),
            "{email}"
        );
    }
    assert_eq!(app.delivered_mail().len(), 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn nobody_invites_above_their_own_role() {
    let app = boot().await;
    assert_eq!(
        invite(&app, ENGINEER, "x@example.com", MemberRole::Observer).await,
        Err(WorkspaceRefusal::Refused(Refused::Forbidden(
            Capability::MemberInvite
        )))
    );
    assert_eq!(
        invite(&app, MAINTAINER, "x@example.com", MemberRole::Owner).await,
        Err(WorkspaceRefusal::Refused(Refused::CannotGrant(
            MemberRole::Owner
        )))
    );
    assert_eq!(
        count(
            &app,
            "SELECT count(*) FROM users WHERE email = 'x@example.com'"
        )
        .await,
        0
    );
    assert_eq!(
        count(&app, "SELECT count(*) FROM audit_log_entries").await,
        0
    );
    assert!(app.delivered_mail().is_empty());
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_implausible_address_is_a_field_problem() {
    let app = boot().await;
    let refused = memberships::invite(
        app.app_db(),
        MINE,
        OWNER,
        "not an address",
        MemberRole::Engineer,
        None,
    )
    .await
    .unwrap()
    .unwrap_err();
    assert!(matches!(refused, Refused::Invalid(ref fields) if fields[0].field == "email"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn invitations_are_rate_limited_per_inviter() {
    let app = boot().await;
    for n in 0..20 {
        invite(
            &app,
            OWNER,
            &format!("person{n}@example.com"),
            MemberRole::Observer,
        )
        .await
        .unwrap_or_else(|refusal| panic!("invitation {n} refused: {refusal:?}"));
    }
    assert!(matches!(
        invite(
            &app,
            OWNER,
            "one-too-many@example.com",
            MemberRole::Observer
        )
        .await,
        Err(WorkspaceRefusal::RateLimited(_))
    ));
    // Another inviter has their own allowance.
    invite(&app, MAINTAINER, "fine@example.com", MemberRole::Observer)
        .await
        .expect("a different inviter is not limited");
}
