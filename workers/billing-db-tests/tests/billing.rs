//! The handoffs between the builder, the meter and the treasury, including the states
//! an interrupted one leaves behind.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use chrono::Duration;
use ryokai_forge::store::OpenBuild;
use ryokai_treasury::{metrics::Metrics, pass};
use support::{DEPLOYMENT, PESEWA, WALLET, World, id, minute};

#[tokio::test]
async fn usage_that_arrives_late_is_charged_once() {
    let world = World::new().await;
    let mut treasury = world.treasury().await;
    let (early, through, next) = (minute(10), minute(9), minute(8));
    world.adjust(100).await;

    world.tick(through, 3 * PESEWA).await;
    assert_eq!(
        treasury.settle_usage(id(WALLET), through).await.unwrap(),
        Some(3)
    );

    // One for a minute before the last window and one for the very minute it ended on.
    world.tick(early, 5 * PESEWA).await;
    world.tick(through, 7 * PESEWA).await;

    // Not again for a minute already settled: a second debit could have the first's
    // window, which the ledger refuses.
    assert_eq!(
        treasury.settle_usage(id(WALLET), through).await.unwrap(),
        None
    );
    assert_eq!(
        treasury.settle_usage(id(WALLET), next).await.unwrap(),
        Some(12)
    );
    assert_eq!(
        treasury.settle_usage(id(WALLET), minute(7)).await.unwrap(),
        None
    );

    assert_eq!(world.balance().await, 85);
    assert!(treasury.reconcile().await.unwrap().is_empty());
    // The debit says it reaches back to the late minute.
    assert_eq!(
        world
            .number(&format!(
                "SELECT count(*) AS n FROM ledger_entries WHERE amount_pesewas = -12 AND period_start = '{}' AND period_end = '{}'",
                early.to_rfc3339(),
                next.to_rfc3339()
            ))
            .await,
        1
    );
}

#[tokio::test]
async fn usage_too_small_for_a_pesewa_is_carried_not_lost() {
    let world = World::new().await;
    let mut treasury = world.treasury().await;
    world.adjust(10).await;

    world.tick(minute(5), PESEWA / 2).await;
    assert_eq!(
        treasury.settle_usage(id(WALLET), minute(5)).await.unwrap(),
        None
    );
    world.tick(minute(5), PESEWA / 2).await;
    assert_eq!(
        treasury.settle_usage(id(WALLET), minute(4)).await.unwrap(),
        Some(1)
    );
    assert_eq!(world.balance().await, 9);
}

#[tokio::test]
async fn an_empty_wallet_is_stopped_once_and_started_by_a_top_up() {
    let world = World::new().await;
    let mut treasury = world.treasury().await;
    let gauges = Metrics::default();

    for _ in 0..2 {
        pass(&mut treasury, &gauges).await.unwrap();
        assert_eq!(world.suspended().await, (1, 1));
        // One message on each channel, however many passes.
        assert_eq!(world.notified().await, 2);
    }

    world.adjust(100).await;
    pass(&mut treasury, &gauges).await.unwrap();
    assert_eq!(world.suspended().await, (0, 0));
}

#[tokio::test]
async fn a_top_up_starts_apps_whose_suspension_was_never_recorded() {
    let world = World::new().await;
    let mut treasury = world.treasury().await;

    // What an interrupted suspension used to leave, paid for before another pass.
    world
        .run("UPDATE environments SET status = 'suspended'")
        .await;
    world.adjust(100).await;

    pass(&mut treasury, &Metrics::default()).await.unwrap();
    assert_eq!(world.suspended().await, (0, 0));
}

#[tokio::test]
async fn a_suspension_that_was_never_recorded_is_recorded_on_the_next_pass() {
    let world = World::new().await;
    let mut treasury = world.treasury().await;
    world
        .run("UPDATE environments SET status = 'suspended'")
        .await;

    for _ in 0..2 {
        pass(&mut treasury, &Metrics::default()).await.unwrap();
        assert_eq!(world.suspended().await, (1, 1));
        assert_eq!(world.notified().await, 2);
    }
}

#[tokio::test]
async fn a_suspension_that_cannot_be_recorded_stops_nothing() {
    let world = World::new().await;
    let mut treasury = world.treasury().await;

    // Fails after the environments and the wallet have both been written.
    world
        .run("REVOKE INSERT ON notifications FROM ryokai_treasury")
        .await;
    assert!(pass(&mut treasury, &Metrics::default()).await.is_err());
    assert_eq!(world.suspended().await, (0, 0));

    world
        .run("GRANT INSERT ON notifications TO ryokai_treasury")
        .await;
    pass(&mut treasury, &Metrics::default()).await.unwrap();
    assert_eq!(world.suspended().await, (1, 1));
    assert_eq!(world.notified().await, 2);
}

#[tokio::test]
async fn a_build_with_no_recorded_end_is_not_charged_past_its_deadline() {
    let world = World::new().await;
    let meter = ryokai_meter::store::Store::connect(&world.url("meter"))
        .await
        .unwrap();
    world
        .building("date_trunc('minute', now()) - interval '3 hours'")
        .await;

    // Thirty minutes and the one the deadline falls in, however often it is asked.
    for through in [minute(60), minute(1)] {
        meter.accrue_builds(minute(240), through).await.unwrap();
        assert_eq!(
            world.number("SELECT count(*) AS n FROM usage_ticks").await,
            31
        );
    }
}

#[tokio::test]
async fn a_build_still_inside_its_deadline_is_charged_as_it_runs() {
    let world = World::new().await;
    let meter = ryokai_meter::store::Store::connect(&world.url("meter"))
        .await
        .unwrap();
    let through = minute(1);
    world
        .building(&format!(
            "'{}'",
            (through - Duration::minutes(4)).to_rfc3339()
        ))
        .await;

    meter.accrue_builds(minute(60), through).await.unwrap();
    assert_eq!(
        world.number("SELECT count(*) AS n FROM usage_ticks").await,
        5
    );
}

#[tokio::test]
async fn an_interrupted_build_is_closed_when_its_job_ended() {
    let world = World::new().await;
    let forge = ryokai_forge::store::Store::connect(&world.url("forge"))
        .await
        .unwrap();
    let started = minute(180);
    world.building(&format!("'{}'", started.to_rfc3339())).await;
    let deployment = id(DEPLOYMENT);

    assert!(
        forge
            .open_build_windows("lagos-1")
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        forge.open_build_windows("accra-1").await.unwrap(),
        vec![OpenBuild {
            deployment_id: deployment,
            cancelled: false
        }]
    );

    forge
        .close_build_window(deployment, Some(started + Duration::minutes(5)))
        .await
        .unwrap();
    assert_eq!(world.window().await, 300);
    assert!(
        forge
            .open_build_windows("accra-1")
            .await
            .unwrap()
            .is_empty()
    );

    // The first end recorded stands.
    forge.close_build_window(deployment, None).await.unwrap();
    assert_eq!(world.window().await, 300);
}

#[tokio::test]
async fn a_build_window_stays_between_its_start_and_its_deadline() {
    let world = World::new().await;
    let forge = ryokai_forge::store::Store::connect(&world.url("forge"))
        .await
        .unwrap();
    let started = minute(180);
    world.building(&format!("'{}'", started.to_rfc3339())).await;

    // The Job is gone, so there is no end to read.
    forge
        .close_build_window(id(DEPLOYMENT), None)
        .await
        .unwrap();
    assert_eq!(world.window().await, 1800);

    // The cluster's clock is behind this one.
    world
        .run("UPDATE deployments SET build_finished_at = NULL")
        .await;
    forge
        .close_build_window(id(DEPLOYMENT), Some(started - Duration::seconds(1)))
        .await
        .unwrap();
    assert_eq!(world.window().await, 0);
}
