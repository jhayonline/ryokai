//! Environment variables: sealing compatible with `conductor`, and the service, run as
//! `ryokai_app`.

mod support;

use std::collections::BTreeMap;

use base64::Engine as _;
use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    services::{Refused, secrets},
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use support::TestApp;

const OWNER: Uuid = Uuid::from_u128(0x1A);
const ENGINEER: Uuid = Uuid::from_u128(0x1C);
const OBSERVER: Uuid = Uuid::from_u128(0x1B);
const STRANGER: Uuid = Uuid::from_u128(0x1D);
const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);
const WEB: Uuid = Uuid::from_u128(0x100);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);
const KEY: [u8; 32] = [7; 32];

/// Sealed by the retired TypeScript API with key `[7; 32]`, and pinned in
/// `workers/conductor/src/secrets.rs` as `SEALED_BY_THE_API`. Opening it here proves
/// the web app reads the same layout `conductor` does.
const SEALED_BY_THE_API: &str = "0OaPd+dX5zXJC14Ckg7uU/VB0NjsdeIKdCnK3cRmkcMZKfrneOs7SbI1HAV3SAum7E9HPAlAjxXEFd6NLV0vgAFjc+FDRsMaats2iA/bg6LOSGL+AfLxcf7plAuBmQ4628w=";

async fn boot() -> TestApp {
    let app = TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'O'), ('{ENGINEER}', 'e@example.com', 'E'),
                 ('{OBSERVER}', 'v@example.com', 'V'), ('{STRANGER}', 's@example.com', 'S');
             INSERT INTO workspaces (id, name, slug) VALUES ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()), ('{MINE}', '{ENGINEER}', 'engineer', now()),
                 ('{MINE}', '{OBSERVER}', 'observer', now()), ('{THEIRS}', '{STRANGER}', 'owner', now());
             INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{WEB}', '{MINE}', 'web', 'web');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{WEB_ENV}', '{WEB}', '{MINE}', 'production', 'production', 'main', '', 'accra-1');"
        ))
        .await
        .unwrap();
    app
}

async fn set(
    app: &TestApp,
    actor: Uuid,
    name: &str,
    value: &str,
) -> Result<secrets::Saved, Refused> {
    secrets::set(app.app_db(), &KEY, MINE, actor, WEB_ENV, name, value, None)
        .await
        .unwrap()
}

/// The set stored at `version`, opened with the test key.
async fn stored(app: &TestApp, version: i32) -> BTreeMap<String, String> {
    let row = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!(
                "SELECT encrypted_values, key_count FROM secret_bundles
                 WHERE environment_id = '{WEB_ENV}' AND version = {version}"
            ),
        ))
        .await
        .unwrap()
        .unwrap();
    let sealed: Vec<u8> = row.try_get("", "encrypted_values").unwrap();
    let values = secrets::open(&KEY, &sealed).unwrap();
    let count: i32 = row.try_get("", "key_count").unwrap();
    assert_eq!(usize::try_from(count).unwrap(), values.len());
    values
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn sealing_round_trips_and_opens_what_the_old_api_sealed() {
    let values = map(&[("DATABASE_URL", "postgres://host/db"), ("EMPTY", "")]);
    let sealed = secrets::seal(&KEY, &values).unwrap();
    assert_eq!(secrets::open(&KEY, &sealed).unwrap(), values);
    // A fresh nonce every time: the same set never seals to the same bytes.
    assert_ne!(secrets::seal(&KEY, &values).unwrap(), sealed);

    let old = base64::engine::general_purpose::STANDARD
        .decode(SEALED_BY_THE_API)
        .unwrap();
    let opened = secrets::open(&KEY, &old).unwrap();
    assert_eq!(opened["DATABASE_URL"], "postgres://host/db");
    assert_eq!(opened["EMPTY"], "");
    assert_eq!(opened["UNICODE"], "Accra ₵");
}

#[test]
fn the_wrong_key_or_a_flipped_bit_is_refused_without_saying_which() {
    let sealed = secrets::seal(&KEY, &map(&[("A", "b")])).unwrap();
    let wrong = secrets::open(&[8; 32], &sealed).unwrap_err().to_string();
    let mut tampered = sealed.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    let flipped = secrets::open(&KEY, &tampered).unwrap_err().to_string();
    assert_eq!(wrong, flipped);
    assert!(secrets::open(&KEY, &[0; 8]).is_err());
}

#[test]
fn the_development_key_is_32_bytes() {
    assert!(secrets::key_from_env(false).is_ok());
}

#[tokio::test]
async fn each_change_is_a_new_version_and_old_ones_stay_as_they_were() {
    let app = boot().await;
    assert_eq!(
        set(&app, OWNER, "API_URL", "https://api.example.com")
            .await
            .unwrap()
            .version,
        1
    );
    assert_eq!(
        set(&app, OWNER, "TOKEN", "s3cret").await.unwrap().version,
        2
    );
    assert_eq!(
        set(&app, OWNER, "API_URL", "https://v2.example.com")
            .await
            .unwrap()
            .version,
        3
    );
    let removed = secrets::remove(app.app_db(), &KEY, MINE, OWNER, WEB_ENV, "TOKEN", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((removed.version, removed.count), (4, 1));

    assert_eq!(
        stored(&app, 1).await,
        map(&[("API_URL", "https://api.example.com")])
    );
    assert_eq!(
        stored(&app, 2).await,
        map(&[("API_URL", "https://api.example.com"), ("TOKEN", "s3cret")])
    );
    assert_eq!(
        stored(&app, 4).await,
        map(&[("API_URL", "https://v2.example.com")])
    );

    let listing = secrets::list(app.app_db(), &KEY, MINE, OBSERVER, WEB_ENV)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (listing.version, listing.names),
        (4, vec!["API_URL".to_owned()])
    );
    assert!(listing.updated_at.is_some());

    let missing = secrets::remove(app.app_db(), &KEY, MINE, OWNER, WEB_ENV, "TOKEN", None)
        .await
        .unwrap();
    assert_eq!(missing, Err(Refused::NotFound));
}

#[tokio::test]
async fn two_changes_at_once_both_survive() {
    let app = boot().await;
    let (a, b) = tokio::join!(
        set(&app, OWNER, "FIRST", "1"),
        set(&app, OWNER, "SECOND", "2")
    );
    let versions = {
        let mut v = [a.unwrap().version, b.unwrap().version];
        v.sort_unstable();
        v
    };
    assert_eq!(versions, [1, 2]);
    assert_eq!(
        stored(&app, 2).await,
        map(&[("FIRST", "1"), ("SECOND", "2")])
    );
}

#[tokio::test]
async fn who_may_see_names_reveal_values_and_change_them() {
    let app = boot().await;
    set(&app, OWNER, "TOKEN", "s3cret").await.unwrap();

    // An observer sees the name, and nothing more.
    let listing = secrets::list(app.app_db(), &KEY, MINE, OBSERVER, WEB_ENV)
        .await
        .unwrap();
    assert_eq!(listing.unwrap().names, ["TOKEN"]);
    let reveal = |actor| secrets::reveal(app.app_db(), &KEY, MINE, actor, WEB_ENV, "TOKEN", None);
    assert_eq!(
        reveal(OBSERVER).await.unwrap(),
        Err(Refused::Forbidden(Capability::SecretRead))
    );
    assert_eq!(
        set(&app, OBSERVER, "X", "y").await,
        Err(Refused::Forbidden(Capability::SecretWrite))
    );
    // An engineer can read a value but not change one.
    assert_eq!(reveal(ENGINEER).await.unwrap(), Ok("s3cret".to_owned()));
    assert_eq!(
        set(&app, ENGINEER, "X", "y").await,
        Err(Refused::Forbidden(Capability::SecretWrite))
    );
    // Another workspace sees nothing at all.
    let theirs = secrets::list(app.app_db(), &KEY, MINE, STRANGER, WEB_ENV)
        .await
        .unwrap();
    assert_eq!(theirs, Err(Refused::NotFound));
    let theirs = secrets::list(app.app_db(), &KEY, THEIRS, STRANGER, WEB_ENV)
        .await
        .unwrap();
    assert_eq!(theirs, Err(Refused::NotFound));
}

#[tokio::test]
async fn the_audit_log_names_variables_and_never_holds_a_value() {
    let app = boot().await;
    set(&app, OWNER, "TOKEN", "s3cret-value").await.unwrap();
    secrets::reveal(app.app_db(), &KEY, MINE, ENGINEER, WEB_ENV, "TOKEN", None)
        .await
        .unwrap()
        .unwrap();

    let rows = app
        .owner()
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT action, coalesce(before::text, '') || ' ' || coalesce(after::text, '') AS payload
             FROM audit_log_entries WHERE action LIKE 'secret.%' ORDER BY created_at",
        ))
        .await
        .unwrap();
    let entries: Vec<(String, String)> = rows
        .iter()
        .map(|row| {
            (
                row.try_get("", "action").unwrap(),
                row.try_get("", "payload").unwrap(),
            )
        })
        .collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].0, "secret.updated");
    assert!(entries[0].1.contains("TOKEN"));
    assert_eq!(entries[1].0, "secret.revealed");
    assert!(entries[1].1.contains("TOKEN"));
    for (_, payload) in &entries {
        assert!(
            !payload.contains("s3cret"),
            "a value reached the audit log: {payload}"
        );
    }
}

#[tokio::test]
async fn names_and_sizes_are_checked() {
    let app = boot().await;
    for (name, reason) in [
        ("PORT", "set by Ryokai"),
        ("1ABC", "starting with a letter"),
        ("HAS-DASH", "letters, numbers and underscores"),
        ("", "Give the variable a name"),
    ] {
        let Err(Refused::Invalid(problems)) = set(&app, OWNER, name, "x").await else {
            panic!("{name:?} was accepted");
        };
        assert!(
            problems[0].message.contains(reason),
            "{name:?}: {}",
            problems[0].message
        );
    }
    let big = "x".repeat(secrets::MAX_VALUE_BYTES + 1);
    let Err(Refused::Invalid(problems)) = set(&app, OWNER, "BIG", &big).await else {
        panic!("a value over the limit was accepted");
    };
    assert_eq!(problems[0].field, "value");

    for n in 0..secrets::MAX_VARIABLES {
        set(&app, OWNER, &format!("V{n}"), "x").await.unwrap();
    }
    let Err(Refused::Invalid(problems)) = set(&app, OWNER, "ONE_TOO_MANY", "x").await else {
        panic!("more than the limit was accepted");
    };
    assert!(problems[0].message.contains("at most"));
    // Replacing one that exists is still fine at the limit.
    assert!(set(&app, OWNER, "V0", "changed").await.is_ok());
}

#[test]
fn a_pasted_env_file_is_read_line_by_line() {
    let parsed = secrets::parse_env(
        "# production\n\nexport API_URL=\"https://api.example.com\"\nTOKEN='a=b=c'\nEMPTY=\nPLAIN = spaced value \n",
    )
    .unwrap();
    assert_eq!(
        parsed,
        map(&[
            ("API_URL", "https://api.example.com"),
            ("TOKEN", "a=b=c"),
            ("EMPTY", ""),
            ("PLAIN", "spaced value"),
        ])
    );
    assert!(secrets::parse_env("").unwrap().is_empty());

    let problems = secrets::parse_env("OK=1\nno equals sign\n9LIVES=x\nPORT=80").unwrap_err();
    assert_eq!(problems.len(), 3);
    assert!(problems[0].starts_with("Line 2:"));
    assert!(problems[1].starts_with("Line 3:"));
    assert!(problems[2].contains("PORT is set by Ryokai"));
}

#[tokio::test]
async fn values_for_checks_are_sealed_kept_apart_and_never_shown() {
    use ryokai_web_ui::backend::services::check_values;

    let app = boot().await;
    let change = |workspace, actor, name, value| {
        check_values::change(
            app.app_db(),
            &KEY,
            workspace,
            actor,
            WEB_ENV,
            name,
            value,
            None,
        )
    };
    set(&app, OWNER, "DATABASE_URL", "real").await.unwrap();

    for (name, value) in [
        ("DATABASE_URL", "first"),
        ("STRIPE_KEY", "test"),
        ("DATABASE_URL", "second"),
    ] {
        change(MINE, OWNER, name, Some(value))
            .await
            .unwrap()
            .unwrap();
    }
    assert_eq!(
        check_values::list(app.app_db(), &KEY, MINE, OBSERVER, WEB_ENV)
            .await
            .unwrap()
            .unwrap(),
        ["DATABASE_URL", "STRIPE_KEY"]
    );
    change(MINE, OWNER, "STRIPE_KEY", None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        change(MINE, OWNER, "STRIPE_KEY", None).await.unwrap(),
        Err(Refused::NotFound)
    );

    let sealed: Vec<u8> = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT encrypted_values FROM release_check_variables".to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "encrypted_values")
        .unwrap();
    assert_eq!(
        secrets::open(&KEY, &sealed).unwrap(),
        map(&[("DATABASE_URL", "second")])
    );
    // What the live site uses is as it was, and no new version of it was made.
    assert_eq!(stored(&app, 1).await, map(&[("DATABASE_URL", "real")]));
    let listing = secrets::list(app.app_db(), &KEY, MINE, OWNER, WEB_ENV)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(listing.version, 1);

    change(MINE, OWNER, "DATABASE_URL", None)
        .await
        .unwrap()
        .unwrap();
    let left = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT 1 FROM release_check_variables".to_owned(),
        ))
        .await
        .unwrap();
    assert!(left.is_none(), "none left is the same as never having any");

    // The same people, and nobody from another workspace.
    assert!(matches!(
        change(MINE, OBSERVER, "A", Some("b")).await.unwrap(),
        Err(Refused::Forbidden(_))
    ));
    for workspace in [MINE, THEIRS] {
        assert_eq!(
            change(workspace, STRANGER, "A", Some("b")).await.unwrap(),
            Err(Refused::NotFound)
        );
    }
    assert!(matches!(
        change(MINE, OWNER, "RYOKAI_RELEASE_CHECK", Some("0"))
            .await
            .unwrap(),
        Err(Refused::Invalid(_))
    ));

    let logged: String = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT string_agg(concat(before, after), ' ') AS logged FROM audit_log_entries"
                .to_owned(),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "logged")
        .unwrap();
    assert!(logged.contains("release_check"));
    assert!(!logged.contains("second"));
}
