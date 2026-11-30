//! Pictures of people and workspaces: who may see and change each, and what is kept.

mod support;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{Value, json};
use support::{Req, TestApp};

const PASSWORD: &str = "a long enough passphrase";

struct Person {
    id: String,
    access: String,
    slug: String,
}

impl Person {
    async fn sign_up(app: &TestApp, email: &str, workspace: &str) -> Self {
        let response = app
            .post_json(
                "/api/auth/sign-up",
                json!({
                    "name": email.split('@').next().unwrap(),
                    "email": email,
                    "workspaceName": workspace,
                    "password": PASSWORD,
                }),
                &Req::browser().client_ip(email),
            )
            .await;
        assert_eq!(response.status(), 201, "{}", response.text());
        let body = response.json();
        Self {
            id: body["user"]["id"].as_str().unwrap().to_owned(),
            access: response.cookie_value("ryokai_access").unwrap(),
            slug: body["workspace"]["slug"].as_str().unwrap().to_owned(),
        }
    }

    fn req(&self) -> Req {
        Req::browser().cookie("ryokai_access", &self.access)
    }

    /// Changes their own picture, or the logo, through the page's own function.
    async fn change(&self, app: &TestApp, workspace: &str, logo: bool, image: &[u8]) -> Value {
        let response = app
            .post_form(
                "/_fn/change-picture",
                &[
                    ("workspace", workspace),
                    ("logo", if logo { "true" } else { "false" }),
                    ("image", &STANDARD.encode(image)),
                ],
                &self.req(),
                false,
            )
            .await;
        assert_eq!(response.status(), 200, "{}", response.text());
        response.json()
    }

    async fn status(&self, app: &TestApp, path: &str) -> u16 {
        app.get_as(path, &self.req()).await.status()
    }
}

/// A picture as a browser would send it, with `note` hidden inside.
fn png(note: &str) -> Vec<u8> {
    let chunk = |name: &[u8], data: &[u8]| {
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        [&length[..], name, data, b"sum!"].concat()
    };
    let side = 256_u32.to_be_bytes();
    [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(b"IHDR", &[&side[..], &side, &[8, 6, 0, 0, 0]].concat()),
        chunk(b"eXIf", note.as_bytes()),
        chunk(b"IDAT", b"pixels"),
        chunk(b"IEND", b""),
    ]
    .concat()
}

/// Adds someone to a workspace, accepted or only invited.
async fn join(app: &TestApp, person: &Person, slug: &str, role: &str, accepted: bool) {
    let accepted = if accepted { "now()" } else { "NULL" };
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO members (workspace_id, user_id, role, accepted_at)
             SELECT id, '{}', '{role}', {accepted} FROM workspaces WHERE slug = '{slug}'",
            person.id
        ))
        .await
        .unwrap();
}

async fn count(app: &TestApp, sql: &str) -> i64 {
    app.owner()
        .query_one_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "n")
        .unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_picture_is_shown_everywhere_and_keeps_nothing_hidden() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let before = ama.change(&app, &ama.slug, false, &png("first")).await;

    let mine = ama
        .change(&app, &ama.slug, false, &png("5.6037 N, 0.1870 W"))
        .await;
    let logo = ama.change(&app, &ama.slug, true, &png("secret note")).await;
    assert_ne!(
        before["address"], mine["address"],
        "a new address each time"
    );

    for changed in [&mine, &logo] {
        assert!(changed["problem"].is_null(), "{changed}");
        let response = app
            .get_as(changed["address"].as_str().unwrap(), &ama.req())
            .await;
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/png");
        assert_eq!(response.headers()["x-content-type-options"], "nosniff");
        assert!(
            response.headers()["cache-control"]
                .to_str()
                .unwrap()
                .starts_with("private")
        );
        for hidden in ["5.6037", "secret note", "eXIf"] {
            assert!(!response.text().contains(hidden), "{hidden}");
        }
    }

    for (page, pictures) in [
        ("team", vec![&mine, &logo]),
        ("settings", vec![&mine, &logo]),
        ("billing", vec![&mine, &logo]),
    ] {
        let html = app
            .get_as(&format!("/{}/{page}", ama.slug), &ama.req())
            .await
            .text()
            .to_owned();
        for picture in pictures {
            let address = picture["address"].as_str().unwrap();
            assert!(
                html.contains(&format!("src=\"{address}\"")),
                "{page}: {address}"
            );
        }
    }
    let audit = app
        .get_as(&format!("/{}/audit", ama.slug), &ama.req())
        .await
        .text()
        .to_owned();
    assert!(audit.contains("changed the workspace logo"), "{audit}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn only_people_who_have_joined_see_the_pictures() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    ama.change(&app, &ama.slug, true, &png("")).await;
    ama.change(&app, &ama.slug, false, &png("")).await;
    kojo.change(&app, &kojo.slug, false, &png("")).await;
    let logo = format!("/api/workspaces/{}/logo.png", ama.slug);
    let hers = format!("/api/workspaces/{}/people/{}/avatar.png", ama.slug, ama.id);
    let his = format!("/api/workspaces/{}/people/{}/avatar.png", ama.slug, kojo.id);

    // Strangers, then only invited: neither sees the other's.
    for invited in [false, true] {
        if invited {
            join(&app, &kojo, &ama.slug, "observer", false).await;
        }
        assert_eq!(kojo.status(&app, &logo).await, 404, "invited: {invited}");
        assert_eq!(kojo.status(&app, &hers).await, 404, "invited: {invited}");
        assert_eq!(ama.status(&app, &his).await, 404, "invited: {invited}");
        let team = app
            .get_as(&format!("/{}/team", ama.slug), &ama.req())
            .await
            .text()
            .to_owned();
        assert!(!team.contains(&his), "invited: {invited}");
    }
    for path in [&logo, &hers] {
        assert_eq!(app.get(path).await.status(), 404, "signed out");
    }

    app.owner()
        .execute_unprepared("UPDATE members SET accepted_at = now() WHERE accepted_at IS NULL")
        .await
        .unwrap();
    for (person, path) in [(&kojo, &logo), (&kojo, &hers), (&ama, &his)] {
        assert_eq!(person.status(&app, path).await, 200, "{path}");
    }
    // The switcher has the logo of a workspace other than the one being looked at.
    let elsewhere = app
        .get_as(&format!("/{}/team", kojo.slug), &kojo.req())
        .await
        .text()
        .to_owned();
    assert!(elsewhere.contains(&logo), "{elsewhere}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn each_picture_is_changed_and_removed_only_by_who_may() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    ama.change(&app, &ama.slug, true, &png("")).await;
    ama.change(&app, &ama.slug, false, &png("")).await;

    // Not a member, then one who may not rename the workspace.
    for role in [None, Some("engineer")] {
        if let Some(role) = role {
            join(&app, &kojo, &ama.slug, role, true).await;
        }
        for image in [png(""), Vec::new()] {
            let refused = kojo.change(&app, &ama.slug, true, &image).await;
            assert!(refused["problem"].is_string(), "{role:?}: {refused}");
        }
    }
    let settings = app
        .get_as(&format!("/{}/settings", ama.slug), &kojo.req())
        .await
        .text()
        .to_owned();
    assert!(settings.contains("Choose your picture"));
    assert!(!settings.contains("Choose a workspace logo"));
    assert!(settings.contains("Changing the logo needs the maintainer role."));

    // Their own, in someone else's workspace, changes only theirs.
    let theirs = kojo.change(&app, &ama.slug, false, &png("")).await;
    assert!(theirs["address"].as_str().unwrap().contains(&kojo.id));
    let removed = kojo.change(&app, &ama.slug, false, &[]).await;
    assert!(removed["problem"].is_null() && removed["address"].is_null());
    assert_eq!(
        count(&app, "SELECT count(*) AS n FROM user_avatars").await,
        1
    );

    // Removing what is not there is fine, and is recorded once.
    for _ in 0..2 {
        let removed = ama.change(&app, &ama.slug, true, &[]).await;
        assert!(removed["problem"].is_null() && removed["address"].is_null());
    }
    assert_eq!(
        count(&app, "SELECT count(*) AS n FROM workspace_logos").await,
        0
    );
    assert_eq!(
        count(
            &app,
            "SELECT count(*) AS n FROM audit_log_entries WHERE action = 'workspace.logo_changed'"
        )
        .await,
        2
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn what_is_not_a_small_picture_is_refused_and_changes_nothing() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kept = ama.change(&app, &ama.slug, false, &png("")).await;

    let mut large = png("");
    large.splice(16..20, 50_000_u32.to_be_bytes());
    for bytes in [
        b"<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>".to_vec(),
        b"\xff\xd8\xff\xe0 a photo".to_vec(),
        large,
        [png(""), vec![0; 400 * 1024]].concat(),
    ] {
        for logo in [false, true] {
            let refused = ama.change(&app, &ama.slug, logo, &bytes).await;
            assert_eq!(
                refused["problem"], "That picture could not be used. Try a different one.",
                "{refused}"
            );
        }
    }
    assert_eq!(
        ama.status(&app, kept["address"].as_str().unwrap()).await,
        200
    );
    assert_eq!(
        count(&app, "SELECT count(*) AS n FROM workspace_logos").await,
        0
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_database_hides_pictures_from_workers_and_anyone_out_of_scope() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    ama.change(&app, &ama.slug, false, &png("")).await;
    ama.change(&app, &ama.slug, true, &png("")).await;

    for table in ["user_avatars", "workspace_logos"] {
        let unscoped: i64 = app
            .app_db()
            .query_one_raw(Statement::from_string(
                DbBackend::Postgres,
                format!("SELECT count(*) AS n FROM {table}"),
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get("", "n")
            .unwrap();
        assert_eq!(unscoped, 0, "{table}");
        assert_eq!(
            count(
                &app,
                &format!(
                    "SELECT count(*) AS n FROM pg_roles
                      WHERE rolname LIKE 'ryokai\\_%' AND rolname <> 'ryokai_app'
                        AND has_any_column_privilege(oid, '{table}', 'SELECT')"
                )
            )
            .await,
            0,
            "{table}"
        );
    }
}
