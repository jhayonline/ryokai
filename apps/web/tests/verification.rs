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
