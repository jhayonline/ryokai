//! The balance warning on every page, the Billing page, and what a database costs
//! before it is added.

mod support;

use ryokai_web_ui::{
    backend::services::{
        billing::{self, Balance, Standing},
        datastores, prices,
    },
    ui::console::actions::{BillingView, UsageView},
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use serde_json::json;
use support::{Req, TestApp};

const ENVIRONMENT: Uuid = Uuid::from_u128(0x200);

async fn sign_up(app: &TestApp, email: &str, workspace: &str) -> (Req, Uuid, Uuid) {
    let response = app
        .post_json(
            "/api/auth/sign-up",
            json!({ "name": "Ama", "email": email, "workspaceName": workspace, "password": "a long enough passphrase" }),
            &Req::browser().client_ip(email),
        )
        .await;
    assert_eq!(response.status(), 201, "{}", response.text());
    let body = response.json();
    let id = |what: &str| Uuid::parse_str(body[what]["id"].as_str().unwrap()).unwrap();
    let access = response.cookie_value("ryokai_access").unwrap();
    (
        Req::browser().cookie("ryokai_access", &access),
        id("workspace"),
        id("user"),
    )
}

async fn sql(app: &TestApp, statement: &str) {
    app.owner().execute_unprepared(statement).await.unwrap();
}

async fn project(app: &TestApp, workspace: Uuid) {
    sql(
        app,
        &format!(
            "INSERT INTO projects (id, workspace_id, name, slug)
                 VALUES ('{ENVIRONMENT}', '{workspace}', 'web', 'web');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{ENVIRONMENT}', '{ENVIRONMENT}', '{workspace}', 'production', 'production', 'main', '', 'accra-1')"
        ),
    )
    .await;
}

/// Money in, then usage, as the treasury records them.
async fn spend(app: &TestApp, workspace: Uuid, left: i64) {
    sql(
        app,
        &format!(
            "UPDATE wallets SET balance_pesewas = {left} WHERE workspace_id = '{workspace}';
             INSERT INTO ledger_entries (workspace_id, wallet_id, kind, amount_pesewas,
                                         balance_after_pesewas, period_start, period_end)
             SELECT workspace_id, id, 'usage_debit', -100, {left}, now() - interval '1 minute', now()
             FROM wallets WHERE workspace_id = '{workspace}'"
        ),
    )
    .await;
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_warning_is_the_treasurys_and_stays_in_its_workspace() {
    let app = TestApp::boot_with_valkey().await;
    let (_, mine, me) = sign_up(&app, "ama@example.com", "Ama Studio").await;
    let (_, _, stranger) = sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    project(&app, mine).await;
    let standing = || async {
        let found = billing::balance(app.app_db(), mine, me).await.unwrap();
        found.unwrap().standing
    };

    // A new workspace is empty, which is where everyone starts.
    assert_eq!(standing().await, Standing::Fine);
    spend(&app, mine, 300).await;
    assert_eq!(standing().await, Standing::Fine, "nobody was warned");
    sql(&app, "UPDATE wallets SET low_balance_notified_at = now()").await;
    assert_eq!(standing().await, Standing::Low);
    sql(
        &app,
        "UPDATE environments SET status = 'suspended';
         UPDATE wallets SET balance_pesewas = -1050",
    )
    .await;
    assert_eq!(
        billing::balance(app.app_db(), mine, me).await.unwrap(),
        Some(Balance {
            pesewas: -1050,
            standing: Standing::Paused
        })
    );
    assert_eq!(
        billing::balance(app.app_db(), mine, stranger)
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn every_page_warns_and_only_says_to_top_up_to_someone_who_can() {
    let app = TestApp::boot_with_valkey().await;
    let (ama, mine, _) = sign_up(&app, "ama@example.com", "Ama Studio").await;
    let (kojo, ..) = sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    project(&app, mine).await;
    let invited = app
        .post_json(
            "/api/workspaces/ama-studio/members",
            json!({ "email": "kojo@example.com", "role": "observer" }),
            &ama,
        )
        .await;
    assert_eq!(invited.status(), 201);

    let page = |path: &'static str, who: Req| {
        let app = &app;
        async move {
            app.get_as(&format!("/ama-studio{path}"), &who)
                .await
                .text()
                .to_owned()
        }
    };
    assert!(!page("", ama.clone()).await.contains("class=\"balance"));

    spend(&app, mine, 420).await;
    sql(&app, "UPDATE wallets SET low_balance_notified_at = now()").await;
    for path in [
        "",
        "/projects",
        "/projects/web",
        "/projects/web/settings",
        "/deployments",
        "/domains",
        "/databases",
        "/usage",
        "/team",
        "/audit",
        "/settings",
        "/new",
    ] {
        let html = page(path, ama.clone()).await;
        assert!(
            html.contains("class=\"balance__title\">Your balance is low: ₵4.20."),
            "{path}"
        );
    }
    let observer = page("", kojo.clone()).await;
    assert!(observer.contains("Only an owner can top up."));
    assert!(observer.contains(">See billing</a>") && !observer.contains(">Top up</a>"));

    sql(
        &app,
        "UPDATE environments SET status = 'suspended';
         UPDATE wallets SET balance_pesewas = -1050, suspended_at = now()",
    )
    .await;
    let paused = page("/projects", ama).await;
    assert!(paused.contains("balance--paused"));
    assert!(paused.contains("more than ₵10.50"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn billing_keeps_the_newest_top_up_if_it_failed() {
    let app = TestApp::boot_with_valkey().await;
    let (ama, mine, me) = sign_up(&app, "ama@example.com", "Ama Studio").await;
    let top_up = |reference: &'static str, status: &'static str, reason: &'static str| {
        let app = &app;
        async move {
            sql(
                app,
                &format!(
                    "INSERT INTO top_ups (workspace_id, wallet_id, provider, provider_reference, channel,
                                          status, amount_pesewas, failure_reason, initiated_by_user_id, created_at)
                     SELECT workspace_id, id, 'sandbox', '{reference}', 'mtn_momo', '{status}', 5000,
                            nullif('{reason}', ''), '{me}', clock_timestamp()
                     FROM wallets WHERE workspace_id = '{mine}'"
                ),
            )
            .await;
        }
    };
    let load = || async {
        let response = app
            .post_form(
                "/_fn/load-billing",
                &[("workspace", "ama-studio")],
                &ama,
                false,
            )
            .await;
        serde_json::from_str::<Option<BillingView>>(response.text())
            .unwrap()
            .unwrap()
    };
    assert!(load().await.empty && load().await.failed.is_none());

    top_up("a", "failed", "failed").await;
    let failed = load().await.failed.unwrap();
    assert!(failed.title.contains("₵50.00"));
    assert_eq!(failed.again, Some(("50.00".into(), "mtn_momo".into())));

    // Paid, but not what was asked for: paying again would be paying twice.
    top_up(
        "b",
        "failed",
        "provider confirmed 4000 pesewas for a 5000 pesewa top-up",
    )
    .await;
    assert_eq!(load().await.failed.unwrap().again, None);

    // A newer one is what matters now.
    top_up("c", "pending", "").await;
    assert!(load().await.failed.is_none());
}

#[tokio::test]
#[serial_test::file_serial]
async fn usage_and_billing_say_the_same_about_charging() {
    let app = TestApp::boot_with_valkey().await;
    let (ama, mine, _) = sign_up(&app, "ama@example.com", "Ama Studio").await;
    project(&app, mine).await;

    let charged = "part of a minute counts as a whole one. It usually comes out of your balance within a few minutes.";
    for path in ["/ama-studio/usage", "/ama-studio/billing"] {
        let html = app.get_as(path, &ama).await.text().to_owned();
        assert!(html.contains(charged), "{path}");
        assert!(!html.contains("Nothing is charged"), "{path}");
    }

    let usage = app
        .post_form(
            "/_fn/load-usage",
            &[("workspace", "ama-studio")],
            &ama,
            false,
        )
        .await;
    let usage: UsageView = serde_json::from_str::<Option<UsageView>>(usage.text())
        .unwrap()
        .unwrap();
    let names: Vec<_> = usage.rates.iter().map(|(name, _)| name.as_str()).collect();
    // Said even before anything is used, which is when it matters most.
    assert!(!usage.any);
    assert_eq!(names, ["Compute", "Builds", "Databases"]);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_new_database_is_the_size_its_price_is_for() {
    let app = TestApp::boot_with_valkey().await;
    let (_, mine, me) = sign_up(&app, "ama@example.com", "Ama Studio").await;
    project(&app, mine).await;
    for (engine, name) in [("postgres", "main"), ("valkey", "cache")] {
        datastores::create(app.app_db(), mine, me, ENVIRONMENT, name, engine, None)
            .await
            .unwrap()
            .unwrap();
    }
    let sizes = app
        .owner()
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT DISTINCT size::text AS size FROM datastores",
        ))
        .await
        .unwrap();
    assert_eq!(sizes.len(), 1);
    let size: String = sizes[0].try_get("", "size").unwrap();
    assert_eq!(size, prices::DATASTORE_SIZE);
}
