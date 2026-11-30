//! The landing page's price form. It stores personal details for people who have no
//! account, so nothing but the owner role may read them back.

mod support;

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use support::{Req, TestApp};

const PATH: &str = "/api/price-alerts";

async fn ask(app: &TestApp, name: &str, email: &str, req: &Req) -> String {
    let response = app
        .post_form(PATH, &[("name", name), ("email", email)], req, true)
        .await;
    assert_eq!(response.status(), 303, "{}", response.text());
    response.headers()["location"].to_str().unwrap().to_owned()
}

async fn saved(app: &TestApp) -> Vec<(String, String)> {
    app.owner()
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT email, name FROM price_alerts ORDER BY email",
        ))
        .await
        .unwrap()
        .iter()
        .map(|row| {
            (
                row.try_get("", "email").unwrap(),
                row.try_get("", "name").unwrap(),
            )
        })
        .collect()
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_address_is_saved_once_and_the_answer_does_not_say_so() {
    let app = TestApp::boot_with_valkey().await;
    let req = Req::browser().client_ip("203.0.113.7");
    let long = "n".repeat(400);

    for (name, email) in [
        (" Ama ", " Ama@Example.com "),
        ("Someone else", "ama@example.com"),
        (long.as_str(), "kojo@example.com"),
    ] {
        assert_eq!(ask(&app, name, email, &req).await, "/#price-alerts-saved");
    }
    assert_eq!(
        saved(&app).await,
        [
            ("ama@example.com".to_owned(), "Ama".to_owned()),
            ("kojo@example.com".to_owned(), "n".repeat(100)),
        ]
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn what_cannot_be_an_address_is_not_saved() {
    let app = TestApp::boot_with_valkey().await;
    let req = Req::browser().client_ip("203.0.113.8");
    let long = format!("{}@example.com", "a".repeat(300));

    // More of them than may be saved in an hour: a mistake does not count.
    for email in ["", "ama", "ama@", "@example.com", "a b@example.com", &long] {
        assert_eq!(
            ask(&app, "Ama", email, &req).await,
            "/#price-alerts-invalid",
            "{email}"
        );
    }
    let missing = app.post_form(PATH, &[], &req, true).await;
    assert_eq!(missing.headers()["location"], "/#price-alerts-invalid");
    assert_eq!(
        ask(&app, "Ama", "ama@example.com", &req).await,
        "/#price-alerts-saved"
    );
    assert_eq!(saved(&app).await.len(), 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn one_visitor_can_only_add_a_few_and_another_site_none() {
    let app = TestApp::boot_with_valkey().await;
    let req = Req::browser().client_ip("203.0.113.9");
    for number in 0..5 {
        let email = format!("person{number}@example.com");
        assert_eq!(ask(&app, "", &email, &req).await, "/#price-alerts-saved");
    }
    assert_eq!(
        ask(&app, "", "person6@example.com", &req).await,
        "/#price-alerts-failed"
    );
    let other = Req::browser().client_ip("203.0.113.10");
    assert_eq!(
        ask(&app, "", "person7@example.com", &other).await,
        "/#price-alerts-saved"
    );
    assert_eq!(saved(&app).await.len(), 6);

    let elsewhere = app
        .post_form(
            PATH,
            &[("email", "person8@example.com")],
            &Req::default().origin("https://elsewhere.example"),
            true,
        )
        .await;
    assert_eq!(elsewhere.status(), 403);
    assert_eq!(saved(&app).await.len(), 6);
}

#[tokio::test]
#[serial_test::file_serial]
async fn without_the_limiter_nothing_is_saved() {
    let app = TestApp::boot().await;
    let req = Req::browser().client_ip("203.0.113.11");
    assert_eq!(
        ask(&app, "Ama", "ama@example.com", &req).await,
        "/#price-alerts-failed"
    );
    assert!(saved(&app).await.is_empty());
}

#[tokio::test]
#[serial_test::file_serial]
async fn only_the_owner_can_read_or_change_the_list() {
    let app = TestApp::boot_with_valkey().await;
    ask(&app, "Ama", "ama@example.com", &Req::browser()).await;

    for statement in [
        "SELECT email FROM price_alerts",
        "UPDATE price_alerts SET name = ''",
        "DELETE FROM price_alerts",
    ] {
        let error = app
            .app_db()
            .execute_unprepared(statement)
            .await
            .expect_err(statement);
        assert!(error.to_string().contains("permission denied"), "{error}");
    }

    // Every role there is, so that a new worker is covered as well.
    let readers = app
        .owner()
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT rolname::text AS name FROM pg_roles
              WHERE rolname LIKE 'ryokai\\_%'
                AND (has_table_privilege(oid, 'price_alerts', 'SELECT')
                     OR has_any_column_privilege(oid, 'price_alerts', 'SELECT'))",
        ))
        .await
        .unwrap()
        .iter()
        .map(|row| row.try_get::<String>("", "name").unwrap())
        .collect::<Vec<_>>();
    assert!(readers.is_empty(), "{readers:?} can read the list");
}
