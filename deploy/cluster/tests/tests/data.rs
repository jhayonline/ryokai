//! A release being checked uses a copy of the app's data, made and deleted by the real
//! steward on the real shared cluster, and one that breaks what is live is stopped
//! before the real data changes.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use support::{ALWAYS_ON, App, World, until};

#[tokio::test(flavor = "multi_thread")]
async fn the_real_data_changes_only_when_a_release_goes_live() {
    let mut world = World::new(App {
        release_check_page: "/ready",
        ..ALWAYS_ON
    })
    .await;
    let variables = [("MESSAGE", "one"), ("PASSWORD", "right")];
    world.save_variables(&variables).await;
    world.deploy_and_wait().await;

    let tenants = world.add_database().await;
    let (real, url) = world.real_database().await;
    let role = real.replacen("db_", "app_", 1);
    tenants
        .connect(&real)
        .await
        .unwrap()
        .batch_execute(&format!(
            "SET ROLE {role}; CREATE TABLE orders (total int); INSERT INTO orders VALUES (1)"
        ))
        .await
        .unwrap();

    // From here the app uses the database, by a copy of the real connection string in a
    // variable of its own. Its page works in the check only if it was given the copy's.
    let with_database = [variables[0], variables[1], ("DATABASE_URL", url.as_str())];
    world.save_variables(&with_database).await;
    world.deploy_and_wait().await;
    let visitor = world.visitor().await;
    visitor.wait_for("one").await;
    world.wait_for_no_check_data(&tenants).await;
    let live = world.active_version().await;

    // One that changes the data as it starts and then does not pass: only a check has
    // this password.
    world.use_image("RYOKAI_TEST_BREAKING_IMAGE").await;
    world.save_check_values(&[("PASSWORD", "wrong")]).await;
    let visits = visitor.keep_visiting();
    let failed = world.deploy().await;
    let output = world.checks_output().await;
    let (status, reason) = world.outcome(failed).await;
    assert_eq!(status, "failed");
    assert!(reason.contains("did not start"), "{reason}");
    assert!(output.contains("migrated chk_"), "{output}");
    assert!(output.contains("checking=1"), "{output}");
    assert!(!output.contains(&real), "{output}");
    assert_eq!(tenants.tables(&real).await, ["orders"]);
    world.wait_for_no_check().await;
    world.wait_for_no_check_data(&tenants).await;

    // One that works, but what is live does not on the data it changed.
    world.save_check_values(&[]).await;
    let stopped = world.deploy().await;
    let output = world.checks_output().await;
    let (status, reason) = world.outcome(stopped).await;
    assert_eq!(status, "failed");
    assert!(
        reason.contains(&format!("revision {live} did not work")),
        "{reason}"
    );
    assert!(output.contains("migrated chk_"), "{output}");
    assert!(!output.contains(&real), "{output}");
    assert_eq!(tenants.tables(&real).await, ["orders"]);
    assert_eq!(world.active_version().await, live);
    visits.were_all("one").await;
    world.wait_for_no_check().await;
    world.wait_for_no_check_data(&tenants).await;

    // Released anyway, it is live and the real data has changed.
    let released = world.release_anyway(stopped).await;
    until("it to be released anyway", 300, || async {
        let (status, reason) = world.outcome(released).await;
        assert_ne!(status, "failed", "{reason}");
        status == "live"
    })
    .await;
    visitor.wait_for("renamed").await;
    assert_eq!(tenants.tables(&real).await, ["purchases"]);
    world.wait_for_no_check_data(&tenants).await;
}
