//! Sessions and refresh-token rotation, run as `ryokai_app`.

mod support;

use loco_rs::auth::jwt::JWT;
use ryokai_web_ui::backend::{
    auth::tokens,
    models::enums::SessionRevocationReason,
    services::{
        RequestContext,
        sessions::{self, Rotation},
    },
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait, prelude::Uuid};

const USER: Uuid = Uuid::from_u128(0x5E55);

async fn boot() -> (support::TestApp, JWT) {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES ('{USER}', 's@example.com', 'S')"
        ))
        .await
        .expect("owner should insert the user");
    let jwt = JWT::new(&jwt_secret(&app));
    (app, jwt)
}

fn jwt_secret(app: &support::TestApp) -> String {
    app.ctx()
        .config
        .auth
        .as_ref()
        .and_then(|auth| auth.jwt.as_ref())
        .expect("test config should define a JWT secret")
        .secret
        .clone()
}

fn context() -> RequestContext {
    RequestContext {
        ip_address: Some("203.0.113.7".to_owned()),
        user_agent: Some("tests".to_owned()),
    }
}

async fn scalar(app: &support::TestApp, sql: &str) -> Option<String> {
    app.owner()
        .query_one_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
        .await
        .expect("query should run")
        .expect("query should return a row")
        .try_get_by_index::<Option<String>>(0)
        .expect("first column should be text")
}

fn rotated(rotation: Rotation) -> sessions::IssuedTokens {
    match rotation {
        Rotation::Rotated(tokens) => tokens,
        other => panic!("expected a rotation, got {other:?}"),
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_new_session_issues_a_verifiable_access_token_and_a_hashed_refresh_token() {
    let (app, jwt) = boot().await;
    let issued = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();

    let claims = tokens::verify_access(&jwt, &issued.access_token).unwrap();
    assert_eq!(claims.user_id, USER);
    assert_eq!(claims.session_id, issued.session_id);
    assert!(
        sessions::is_live(app.app_db(), issued.session_id)
            .await
            .unwrap()
    );

    let stored = scalar(&app, "SELECT encode(token_hash, 'hex') FROM refresh_tokens")
        .await
        .unwrap();
    assert_eq!(
        stored,
        hex(&tokens::hash_opaque(&issued.refresh_token)),
        "only the hash is stored"
    );
    assert_eq!(
        scalar(&app, "SELECT ip_address FROM sessions")
            .await
            .as_deref(),
        Some("203.0.113.7")
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn rotation_consumes_the_presented_token_and_chains_its_replacement() {
    let (app, jwt) = boot().await;
    let first = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();
    let second = rotated(
        sessions::rotate(app.app_db(), &jwt, &first.refresh_token)
            .await
            .unwrap(),
    );
    assert_eq!(second.session_id, first.session_id);
    assert_ne!(second.refresh_token, first.refresh_token);

    let third = rotated(
        sessions::rotate(app.app_db(), &jwt, &second.refresh_token)
            .await
            .unwrap(),
    );
    assert_eq!(third.session_id, first.session_id);
    assert_eq!(
        scalar(
            &app,
            "SELECT count(*)::text FROM refresh_tokens
             WHERE consumed_at IS NOT NULL AND replaced_by_id IS NOT NULL"
        )
        .await
        .as_deref(),
        Some("2")
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn reusing_a_consumed_token_revokes_the_whole_session() {
    let (app, jwt) = boot().await;
    let stolen = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();
    let legitimate = rotated(
        sessions::rotate(app.app_db(), &jwt, &stolen.refresh_token)
            .await
            .unwrap(),
    );

    match sessions::rotate(app.app_db(), &jwt, &stolen.refresh_token)
        .await
        .unwrap()
    {
        Rotation::ReuseDetected {
            session_id,
            user_id,
        } => {
            assert_eq!(session_id, stolen.session_id);
            assert_eq!(user_id, USER);
        }
        other => panic!("expected reuse detection, got {other:?}"),
    }

    assert!(
        !sessions::is_live(app.app_db(), stolen.session_id)
            .await
            .unwrap()
    );
    assert_eq!(
        scalar(&app, "SELECT revoked_reason::text FROM sessions")
            .await
            .as_deref(),
        Some("refresh_token_reuse")
    );
    assert!(matches!(
        sessions::rotate(app.app_db(), &jwt, &legitimate.refresh_token)
            .await
            .unwrap(),
        Rotation::Rejected
    ));
}

#[tokio::test]
#[serial_test::file_serial]
async fn unknown_expired_and_revoked_tokens_are_rejected() {
    let (app, jwt) = boot().await;
    assert!(matches!(
        sessions::rotate(app.app_db(), &jwt, "never-issued")
            .await
            .unwrap(),
        Rotation::Rejected
    ));

    let expiring = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();
    app.owner()
        .execute_unprepared(
            "UPDATE refresh_tokens SET issued_at = now() - interval '2 days',
                                       expires_at = now() - interval '1 day'",
        )
        .await
        .unwrap();
    assert!(matches!(
        sessions::rotate(app.app_db(), &jwt, &expiring.refresh_token)
            .await
            .unwrap(),
        Rotation::Rejected
    ));

    let revoked = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();
    sessions::revoke(
        app.app_db(),
        revoked.session_id,
        SessionRevocationReason::SignedOut,
    )
    .await
    .unwrap();
    assert!(
        !sessions::is_live(app.app_db(), revoked.session_id)
            .await
            .unwrap()
    );
    assert!(matches!(
        sessions::rotate(app.app_db(), &jwt, &revoked.refresh_token)
            .await
            .unwrap(),
        Rotation::Rejected
    ));
}

#[tokio::test]
#[serial_test::file_serial]
async fn two_concurrent_refreshes_with_one_token_cannot_both_succeed() {
    let (app, jwt) = boot().await;
    let issued = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();

    // Hold the token row from another transaction so both refreshes are guaranteed to
    // be in flight at once. Without this, one may finish before the other starts and
    // the test would pass even with no locking at all.
    let blocker = app.owner().begin().await.unwrap();
    blocker
        .execute_unprepared("SELECT 1 FROM refresh_tokens FOR UPDATE")
        .await
        .unwrap();

    let refresh = |token: String| {
        let db = app.app_db().clone();
        let jwt = JWT::new(&jwt_secret(&app));
        tokio::spawn(async move { sessions::rotate(&db, &jwt, &token).await })
    };
    let left = refresh(issued.refresh_token.clone());
    let right = refresh(issued.refresh_token.clone());
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !left.is_finished() && !right.is_finished(),
        "both refreshes should be waiting on the held row"
    );
    blocker.commit().await.unwrap();

    let outcomes = [left.await.unwrap().unwrap(), right.await.unwrap().unwrap()];
    let successes = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, Rotation::Rotated(_)))
        .count();
    let reuses = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, Rotation::ReuseDetected { .. }))
        .count();
    assert_eq!((successes, reuses), (1, 1), "{outcomes:?}");
    assert_eq!(
        scalar(
            &app,
            "SELECT count(*)::text FROM refresh_tokens WHERE consumed_at IS NULL"
        )
        .await
        .as_deref(),
        Some("1"),
        "exactly one live token may descend from one presented token"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn signing_out_everywhere_can_spare_the_current_session() {
    let (app, jwt) = boot().await;
    let current = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();
    let other = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();
    let another = sessions::create(app.app_db(), &jwt, USER, &context())
        .await
        .unwrap();

    let revoked = sessions::revoke_all(
        app.app_db(),
        USER,
        SessionRevocationReason::PasswordChanged,
        Some(current.session_id),
    )
    .await
    .unwrap();
    assert_eq!(revoked, 2);
    assert!(
        sessions::is_live(app.app_db(), current.session_id)
            .await
            .unwrap()
    );
    assert!(
        !sessions::is_live(app.app_db(), other.session_id)
            .await
            .unwrap()
    );
    assert!(
        !sessions::is_live(app.app_db(), another.session_id)
            .await
            .unwrap()
    );

    assert_eq!(
        sessions::revoke_all(
            app.app_db(),
            USER,
            SessionRevocationReason::PasswordChanged,
            None
        )
        .await
        .unwrap(),
        1
    );
    assert!(
        !sessions::is_live(app.app_db(), current.session_id)
            .await
            .unwrap()
    );
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
