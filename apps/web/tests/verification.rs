//! Email verification and password reset, run as `ryokai_app`.

mod support;

use ryokai_web_ui::backend::services::{
    RequestContext,
    accounts::{self, CreatedAccount, SignUp, SignUpInput},
    sessions,
    verification::{self, EmailVerification, PasswordReset},
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};

const OLD_PASSWORD: &str = "the original passphrase";
const NEW_PASSWORD: &str = "a brand new passphrase";

async fn signed_up(app: &support::TestApp) -> CreatedAccount {
    let input = SignUpInput {
        email: "ama@example.com".to_owned(),
        name: "Ama".to_owned(),
        password: OLD_PASSWORD.to_owned(),
        workspace_name: "Ama Studio".to_owned(),
        request: RequestContext::default(),
    };
    match accounts::sign_up(app.app_db(), input).await.unwrap() {
        SignUp::Created(created) => created,
        other => panic!("sign-up should succeed, got {other:?}"),
    }
}

async fn scalar(app: &support::TestApp, sql: &str) -> Option<String> {
    app.owner()
        .query_one_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index::<Option<String>>(0)
        .unwrap()
}

fn request() -> RequestContext {
    RequestContext {
        ip_address: Some("192.0.2.44".to_owned()),
        user_agent: Some("tests".to_owned()),
    }
}

// --- email verification ------------------------------------------------------

#[tokio::test]
#[serial_test::file_serial]
async fn a_verification_token_verifies_the_address_once() {
    let app = support::TestApp::boot().await;
    let account = signed_up(&app).await;

    assert_eq!(
        verification::verify_email(app.app_db(), &account.verification_token)
            .await
            .unwrap(),
        EmailVerification::Verified {
            user_id: account.user_id
        }
    );
    assert_eq!(
        scalar(
            &app,
            "SELECT (email_verified_at IS NOT NULL)::text FROM users"
        )
        .await
        .as_deref(),
        Some("true")
    );
    assert_eq!(
        scalar(
            &app,
            "SELECT count(*)::text FROM audit_log_entries WHERE action = 'email.verified'"
        )
        .await
        .as_deref(),
        Some("1")
    );
    assert_eq!(
        verification::verify_email(app.app_db(), &account.verification_token)
            .await
            .unwrap(),
        EmailVerification::AlreadyVerified {
            user_id: account.user_id
        }
    );
    assert_eq!(
        verification::issue_email_verification(app.app_db(), account.user_id)
            .await
            .unwrap(),
        None,
        "a verified address needs no new token"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn reissuing_a_verification_token_invalidates_the_previous_one() {
    let app = support::TestApp::boot().await;
    let account = signed_up(&app).await;
    let fresh = verification::issue_email_verification(app.app_db(), account.user_id)
        .await
        .unwrap()
        .expect("an unverified user should get a token");

    assert_eq!(
        verification::verify_email(app.app_db(), &account.verification_token)
            .await
            .unwrap(),
        EmailVerification::Invalid
    );
    assert!(matches!(
        verification::verify_email(app.app_db(), &fresh)
            .await
            .unwrap(),
        EmailVerification::Verified { .. }
    ));
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_expired_or_unknown_verification_token_is_invalid() {
    let app = support::TestApp::boot().await;
    let account = signed_up(&app).await;
    app.owner()
        .execute_unprepared(
            "UPDATE email_verification_tokens SET expires_at = now() - interval '1 minute'",
        )
        .await
        .unwrap();
    for token in [account.verification_token.as_str(), "never-issued"] {
        assert_eq!(
            verification::verify_email(app.app_db(), token)
                .await
                .unwrap(),
            EmailVerification::Invalid
        );
    }
}

// --- password reset ----------------------------------------------------------

#[tokio::test]
#[serial_test::file_serial]
async fn a_reset_is_only_issued_for_a_known_address() {
    let app = support::TestApp::boot().await;
    let account = signed_up(&app).await;

    let issued = verification::request_password_reset(app.app_db(), " AMA@example.com ")
        .await
        .unwrap()
        .expect("a known address should get a reset");
    assert_eq!(issued.user_id, account.user_id);
    assert_eq!(issued.name, "Ama");
    assert!(
        verification::request_password_reset(app.app_db(), "nobody@example.com")
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_reset_changes_the_password_and_signs_out_every_session() {
    let app = support::TestApp::boot().await;
    let account = signed_up(&app).await;
    let jwt = app.jwt();
    let laptop = sessions::create(app.app_db(), &jwt, account.user_id, &request())
        .await
        .unwrap();
    let phone = sessions::create(app.app_db(), &jwt, account.user_id, &request())
        .await
        .unwrap();

    let issued = verification::request_password_reset(app.app_db(), "ama@example.com")
        .await
        .unwrap()
        .unwrap();
    let outcome = verification::reset_password(
        app.app_db(),
        &issued.token,
        NEW_PASSWORD.to_owned(),
        request(),
    )
    .await
    .unwrap();
    assert_eq!(
        outcome,
        PasswordReset::Reset {
            user_id: account.user_id,
            sessions_revoked: 2,
            memberships_accepted: 0,
        }
    );

    for session in [laptop.session_id, phone.session_id] {
        assert!(!sessions::is_live(app.app_db(), session).await.unwrap());
    }
    assert_eq!(
        scalar(
            &app,
            "SELECT string_agg(DISTINCT revoked_reason::text, ',') FROM sessions"
        )
        .await
        .as_deref(),
        Some("password_changed")
    );
    assert!(
        accounts::verify_credentials(app.app_db(), "ama@example.com", NEW_PASSWORD)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        accounts::verify_credentials(app.app_db(), "ama@example.com", OLD_PASSWORD)
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        scalar(
            &app,
            "SELECT ip_address FROM audit_log_entries WHERE action = 'password.reset'"
        )
        .await
        .as_deref(),
        Some("192.0.2.44")
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_reset_token_works_once_and_retires_its_siblings() {
    let app = support::TestApp::boot().await;
    signed_up(&app).await;
    let older = verification::request_password_reset(app.app_db(), "ama@example.com")
        .await
        .unwrap()
        .unwrap();
    let newer = verification::request_password_reset(app.app_db(), "ama@example.com")
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        verification::reset_password(
            app.app_db(),
            &older.token,
            NEW_PASSWORD.to_owned(),
            request()
        )
        .await
        .unwrap(),
        PasswordReset::Invalid,
        "requesting a new reset retires the previous token"
    );
    assert!(matches!(
        verification::reset_password(
            app.app_db(),
            &newer.token,
            NEW_PASSWORD.to_owned(),
            request()
        )
        .await
        .unwrap(),
        PasswordReset::Reset { .. }
    ));
    assert_eq!(
        verification::reset_password(
            app.app_db(),
            &newer.token,
            "yet another passphrase".to_owned(),
            request()
        )
        .await
        .unwrap(),
        PasswordReset::Invalid
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_expired_reset_token_is_invalid() {
    let app = support::TestApp::boot().await;
    signed_up(&app).await;
    let issued = verification::request_password_reset(app.app_db(), "ama@example.com")
        .await
        .unwrap()
        .unwrap();
    app.owner()
        .execute_unprepared(
            "UPDATE password_reset_tokens SET expires_at = now() - interval '1 minute'",
        )
        .await
        .unwrap();
    assert_eq!(
        verification::reset_password(
            app.app_db(),
            &issued.token,
            NEW_PASSWORD.to_owned(),
            request()
        )
        .await
        .unwrap(),
        PasswordReset::Invalid
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_weak_new_password_is_refused_without_spending_the_token() {
    let app = support::TestApp::boot().await;
    signed_up(&app).await;
    let issued = verification::request_password_reset(app.app_db(), "ama@example.com")
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        verification::reset_password(app.app_db(), &issued.token, "short".to_owned(), request())
            .await
            .unwrap(),
        PasswordReset::WeakPassword(_)
    ));
    assert!(matches!(
        verification::reset_password(
            app.app_db(),
            &issued.token,
            NEW_PASSWORD.to_owned(),
            request()
        )
        .await
        .unwrap(),
        PasswordReset::Reset { .. }
    ));
}

#[tokio::test]
#[serial_test::file_serial]
async fn tokens_cannot_cross_between_verification_and_reset() {
    let app = support::TestApp::boot().await;
    let account = signed_up(&app).await;
    let reset = verification::request_password_reset(app.app_db(), "ama@example.com")
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        verification::reset_password(
            app.app_db(),
            &account.verification_token,
            NEW_PASSWORD.to_owned(),
            request()
        )
        .await
        .unwrap(),
        PasswordReset::Invalid
    );
    assert_eq!(
        verification::verify_email(app.app_db(), &reset.token)
            .await
            .unwrap(),
        EmailVerification::Invalid
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_reset_accepts_pending_invitations_and_audits_every_workspace() {
    let app = support::TestApp::boot().await;
    let account = signed_up(&app).await;
    let invited_to = Uuid::from_u128(0x0001_A717);
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO workspaces (id, name, slug) VALUES ('{invited_to}', 'Kofi & Co', 'kofi-co');
             INSERT INTO members (workspace_id, user_id, role)
                 VALUES ('{invited_to}', '{}', 'engineer');",
            account.user_id
        ))
        .await
        .unwrap();

    let issued = verification::request_password_reset(app.app_db(), "ama@example.com")
        .await
        .unwrap()
        .unwrap();
    let PasswordReset::Reset {
        memberships_accepted,
        ..
    } = verification::reset_password(
        app.app_db(),
        &issued.token,
        NEW_PASSWORD.to_owned(),
        request(),
    )
    .await
    .unwrap()
    else {
        panic!("reset should succeed");
    };
    assert_eq!(memberships_accepted, 1);
    assert_eq!(
        scalar(
            &app,
            "SELECT count(*)::text FROM members WHERE accepted_at IS NULL"
        )
        .await
        .as_deref(),
        Some("0")
    );
    assert_eq!(
        scalar(
            &app,
            "SELECT count(DISTINCT workspace_id)::text FROM audit_log_entries
             WHERE action = 'password.reset'"
        )
        .await
        .as_deref(),
        Some("2")
    );
}
