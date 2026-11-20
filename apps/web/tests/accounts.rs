//! Sign-up and credential checks, run as `ryokai_app`.

mod support;

use ryokai_web_ui::backend::services::{
    RequestContext,
    accounts::{self, SignUp, SignUpInput},
};
use sea_orm::{ConnectionTrait, DbBackend, Statement};

fn input(email: &str, workspace: &str) -> SignUpInput {
    SignUpInput {
        email: email.to_owned(),
        name: "Ama Mensah".to_owned(),
        password: "a long enough passphrase".to_owned(),
        workspace_name: workspace.to_owned(),
        request: RequestContext {
            ip_address: Some("203.0.113.9".to_owned()),
            user_agent: Some("tests".to_owned()),
        },
    }
}

async fn count(app: &support::TestApp, table: &str) -> i64 {
    app.owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT count(*) FROM {table}"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index::<i64>(0)
        .unwrap()
}

const ACCOUNT_TABLES: [&str; 7] = [
    "users",
    "user_credentials",
    "workspaces",
    "members",
    "wallets",
    "email_verification_tokens",
    "audit_log_entries",
];

#[tokio::test]
#[serial_test::file_serial]
async fn sign_up_builds_a_complete_account_in_one_step() {
    let app = support::TestApp::boot().await;
    let created = match accounts::sign_up(app.app_db(), input("ama@example.com", "Ama Studio"))
        .await
        .unwrap()
    {
        SignUp::Created(created) => created,
        other => panic!("expected an account, got {other:?}"),
    };
    assert_eq!(created.workspace_slug, "ama-studio");
    assert!(!created.verification_token.is_empty());

    for table in ACCOUNT_TABLES {
        assert_eq!(count(&app, table).await, 1, "{table}");
    }
    let member = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT m.role::text AS role, m.accepted_at IS NOT NULL AS accepted,
                    w.id = m.workspace_id AS same_workspace,
                    a.action, a.ip_address
             FROM members m, workspaces w, audit_log_entries a"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(member.try_get::<String>("", "role").unwrap(), "owner");
    assert!(member.try_get::<bool>("", "accepted").unwrap());
    assert!(member.try_get::<bool>("", "same_workspace").unwrap());
    assert_eq!(
        member.try_get::<String>("", "action").unwrap(),
        "workspace.created"
    );
    assert_eq!(
        member.try_get::<String>("", "ip_address").unwrap(),
        "203.0.113.9"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_failure_part_way_leaves_nothing_behind() {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(
            "CREATE FUNCTION refuse_wallet() RETURNS trigger LANGUAGE plpgsql AS
                 $$ BEGIN RAISE EXCEPTION 'injected failure'; END $$;
             CREATE TRIGGER refuse_wallet BEFORE INSERT ON wallets
                 FOR EACH ROW EXECUTE FUNCTION refuse_wallet();",
        )
        .await
        .unwrap();

    let error = accounts::sign_up(app.app_db(), input("ama@example.com", "Ama Studio"))
        .await
        .expect_err("the injected failure should surface");
    assert!(error.to_string().contains("injected failure"), "{error}");
    for table in ACCOUNT_TABLES {
        assert_eq!(count(&app, table).await, 0, "{table} must be empty");
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_taken_email_is_reported_and_leaves_nothing_behind() {
    let app = support::TestApp::boot().await;
    assert!(matches!(
        accounts::sign_up(app.app_db(), input("ama@example.com", "First"))
            .await
            .unwrap(),
        SignUp::Created(_)
    ));
    assert!(matches!(
        accounts::sign_up(app.app_db(), input("  AMA@Example.com ", "Second"))
            .await
            .unwrap(),
        SignUp::EmailTaken
    ));
    assert_eq!(count(&app, "users").await, 1);
    assert_eq!(count(&app, "workspaces").await, 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_taken_slug_moves_on_to_a_suffixed_candidate() {
    let app = support::TestApp::boot().await;
    let SignUp::Created(first) =
        accounts::sign_up(app.app_db(), input("one@example.com", "Ama Studio"))
            .await
            .unwrap()
    else {
        panic!("first sign-up should succeed");
    };
    let SignUp::Created(second) =
        accounts::sign_up(app.app_db(), input("two@example.com", "Ama Studio"))
            .await
            .unwrap()
    else {
        panic!("second sign-up should succeed");
    };
    assert_eq!(first.workspace_slug, "ama-studio");
    assert!(
        second.workspace_slug.starts_with("ama-studio-"),
        "{}",
        second.workspace_slug
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn invalid_input_is_reported_per_field_and_writes_nothing() {
    let app = support::TestApp::boot().await;
    let mut bad = input("not-an-email", "   ");
    bad.name = String::new();
    bad.password = "short".to_owned();
    let SignUp::Invalid(errors) = accounts::sign_up(app.app_db(), bad).await.unwrap() else {
        panic!("expected field errors");
    };
    let fields: Vec<&str> = errors.iter().map(|error| error.field).collect();
    assert_eq!(fields, ["name", "email", "workspaceName", "password"]);
    assert_eq!(count(&app, "users").await, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn credentials_verify_only_for_the_right_password() {
    let app = support::TestApp::boot().await;
    accounts::sign_up(app.app_db(), input("ama@example.com", "Ama Studio"))
        .await
        .unwrap();

    let signed_in = accounts::verify_credentials(
        app.app_db(),
        " Ama@Example.COM ",
        "a long enough passphrase",
    )
    .await
    .unwrap()
    .expect("the right password should verify");
    assert_eq!(signed_in.name, "Ama Mensah");
    assert!(!signed_in.email_verified);

    assert!(
        accounts::verify_credentials(app.app_db(), "ama@example.com", "the wrong passphrase")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        accounts::verify_credentials(app.app_db(), "nobody@example.com", "any passphrase at all")
            .await
            .unwrap()
            .is_none()
    );
}
