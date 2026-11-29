//! A release is checked in a private copy before the site is switched to it, so one
//! that does not work never reaches the site.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use support::{ALWAYS_ON, App, World, until};

const GOOD: &[(&str, &str)] = &[("MESSAGE", "one"), ("PASSWORD", "right")];
const CRASHES: &[(&str, &str)] = &[("MESSAGE", "two"), ("CRASH", "yes")];

#[tokio::test(flavor = "multi_thread")]
async fn a_release_that_works_is_checked_without_visitors_and_then_takes_over() {
    let world = World::new(ALWAYS_ON).await;
    world.save_variables(GOOD).await;
    world.deploy_and_wait().await;
    let visitor = world.visitor().await;
    visitor.wait_for("one").await;

    world
        .save_variables(&[("MESSAGE", "two"), ("PASSWORD", "right")])
        .await;
    let visits = visitor.keep_visiting();
    let deployment = world.deploy().await;

    // What the copy was asked for, read for as long as there is one.
    let mut requests = String::new();
    until("the release to go live", 240, || async {
        world.outcome(deployment).await.0 == "live" || !world.check_pods().await.is_empty()
    })
    .await;
    while let Some(pod) = world.check_pods().await.first() {
        let log = world.log_of(pod).await;
        if log.len() > requests.len() {
            requests = log;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    let requests: Vec<_> = requests
        .lines()
        .filter(|line| line.starts_with("request"))
        .collect();
    assert!(
        !requests.is_empty(),
        "the copy was never even probed, or its log was empty"
    );
    assert!(
        requests.iter().all(|line| line.contains("from kube-probe")),
        "{requests:?}"
    );

    until("the release to go live", 240, || async {
        let (status, reason) = world.outcome(deployment).await;
        assert_ne!(status, "failed", "{reason}");
        status == "live"
    })
    .await;
    visitor.wait_for("two").await;
    world.wait_for_no_check().await;

    // Nobody who was answered before the switch got the new version, and it was one
    // switch: after the last of the old answers there are only new ones.
    let answers: Vec<_> = visits.stop().await.into_iter().flatten().collect();
    let first_new = answers.iter().position(|answer| answer == "two").unwrap();
    assert!(first_new > 20, "switched after only {first_new} visits");
    assert!(
        answers[..first_new].iter().all(|answer| answer == "one"),
        "{answers:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn variables_that_stop_the_app_starting_never_reach_the_site() {
    let world = World::new(ALWAYS_ON).await;
    world.save_variables(GOOD).await;
    world.deploy_and_wait().await;
    let visitor = world.visitor().await;
    visitor.wait_for("one").await;
    let pods = world.site_pods().await;
    let secrets = world.variable_secrets().await;
    assert_eq!((pods.len(), secrets.len()), (1, 1), "{pods:?} {secrets:?}");

    world.save_variables(CRASHES).await;
    let visits = visitor.keep_visiting();
    let deployment = world.deploy().await;
    until("the check to start", 60, || async {
        !world.check_pods().await.is_empty()
    })
    .await;
    let reason = world.wait_for_failure(deployment).await;
    assert!(reason.contains("still set to revision 1"), "{reason}");

    // The same pod throughout, so nothing was restarted, and every visit answered.
    world.wait_for_no_check().await;
    visits.were_all("one").await;
    assert_eq!(world.active_version().await, 1);
    assert_eq!(world.site_pods().await, pods);

    // And if that pod is lost, its replacement has the variables that work.
    world.get(&["delete", "pod", &pods[0], "--wait=true"]).await;
    visitor.wait_for("one").await;
    assert_ne!(world.site_pods().await, pods);

    // The ones that did not work do not stay in the cluster.
    until("the unused variables to be removed", 90, || async {
        world.variable_secrets().await == secrets
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_caught_by_the_release_check_page() {
    let world = World::new(App {
        release_check_page: "/ready",
        ..ALWAYS_ON
    })
    .await;
    world.save_variables(GOOD).await;
    world.deploy_and_wait().await;
    let visitor = world.visitor().await;
    visitor.wait_for("one").await;

    // It starts, and answers visitors. Only its own page knows that it does not work.
    world
        .save_variables(&[("MESSAGE", "two"), ("PASSWORD", "wrong")])
        .await;
    let visits = visitor.keep_visiting();
    let deployment = world.deploy().await;
    let reason = world.wait_for_failure(deployment).await;
    assert!(reason.contains("release check page (/ready)"), "{reason}");
    world.wait_for_no_check().await;
    visits.were_all("one").await;
    assert_eq!(world.active_version().await, 1);

    // Put right, the same thing passes.
    world
        .save_variables(&[("MESSAGE", "two"), ("PASSWORD", "right")])
        .await;
    world.deploy_and_wait().await;
    visitor.wait_for("two").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn running_out_of_money_during_a_check_keeps_the_version_that_works() {
    let world = World::new(ALWAYS_ON).await;
    world.save_variables(GOOD).await;
    world.deploy_and_wait().await;
    let visitor = world.visitor().await;
    visitor.wait_for("one").await;

    world.save_variables(CRASHES).await;
    let deployment = world.deploy().await;
    until("the check to start", 60, || async {
        !world.check_pods().await.is_empty()
    })
    .await;

    // As the treasury does.
    world.set_status("suspended").await;
    until("everything to stop", 120, || async {
        world.site_pods().await.is_empty() && world.check_pods().await.is_empty()
    })
    .await;
    let reason = world.wait_for_failure(deployment).await;
    assert!(reason.contains("suspended"), "{reason}");
    assert!(visitor.visit().await.is_err());

    // And as it does after a top-up.
    world.set_status("created").await;
    visitor.wait_for("one").await;
    assert_eq!(world.active_version().await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_release_that_fails_while_the_app_is_asleep_does_not_change_what_wakes() {
    let world = World::new(App {
        may_sleep: true,
        ..ALWAYS_ON
    })
    .await;
    world.save_variables(GOOD).await;
    world.deploy_and_wait().await;
    let visitor = world.visitor().await;
    visitor.wait_for("one").await;
    until("the app to fall asleep", 300, || async {
        world.site_pods().await.is_empty()
    })
    .await;

    // Checked without waking the site, and without needing anybody to visit it.
    world.save_variables(CRASHES).await;
    let deployment = world.deploy().await;
    until("the check to start", 60, || async {
        !world.check_pods().await.is_empty()
    })
    .await;
    assert!(world.site_pods().await.is_empty());
    world.wait_for_failure(deployment).await;
    world.wait_for_no_check().await;
    assert!(world.site_pods().await.is_empty());

    // The next visit wakes the version that works.
    visitor.wait_for("one").await;
    assert_eq!(world.active_version().await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_release_made_while_the_app_is_asleep_goes_live_with_nobody_visiting() {
    let world = World::new(App {
        may_sleep: true,
        ..ALWAYS_ON
    })
    .await;
    world.save_variables(GOOD).await;
    world.deploy_and_wait().await;
    until("the app to fall asleep", 300, || async {
        world.site_pods().await.is_empty()
    })
    .await;

    world
        .save_variables(&[("MESSAGE", "two"), ("PASSWORD", "right")])
        .await;
    world.deploy_and_wait().await;
    world.visitor().await.wait_for("two").await;
}
