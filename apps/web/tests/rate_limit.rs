//! Rate limits against a real Valkey.

mod support;

use redis::AsyncCommands;
use ryokai_web_ui::backend::integrations::rate_limit::{Policy, RateLimiter};
use testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner};
use testcontainers_modules::redis::Redis;

async fn valkey() -> (ContainerAsync<Redis>, String) {
    let container = Redis::default()
        .with_name("valkey/valkey")
        .with_tag("8-alpine")
        .start()
        .await
        .expect("Valkey test container should start");
    let host = container.get_host().await.expect("container host");
    let port = container
        .get_host_port_ipv4(6379)
        .await
        .expect("Valkey port");
    (container, format!("redis://{host}:{port}"))
}

#[tokio::test]
#[serial_test::file_serial]
async fn attempts_are_allowed_up_to_the_limit_and_then_refused() {
    let (_valkey, url) = valkey().await;
    let limiter = RateLimiter::new(&url).unwrap();
    let limit = Policy::SignIn.limit();

    for attempt in 1..=limit {
        let decision = limiter.consume(Policy::SignIn, "ama@example.com").await;
        assert!(decision.allowed, "attempt {attempt}");
        assert_eq!(decision.remaining, limit - attempt);
    }
    let refused = limiter.consume(Policy::SignIn, "ama@example.com").await;
    assert!(!refused.allowed);
    assert_eq!(refused.remaining, 0);
    assert!(
        refused.retry_after_seconds > 0
            && refused.retry_after_seconds <= Policy::SignIn.window_seconds()
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn counters_are_kept_per_policy_and_per_identity() {
    let (_valkey, url) = valkey().await;
    let limiter = RateLimiter::new(&url).unwrap();
    for _ in 0..Policy::SignIn.limit() {
        limiter.consume(Policy::SignIn, "ama@example.com").await;
    }
    assert!(
        !limiter
            .consume(Policy::SignIn, "ama@example.com")
            .await
            .allowed
    );
    assert!(
        limiter
            .consume(Policy::SignIn, "kofi@example.com")
            .await
            .allowed
    );
    assert!(
        limiter
            .consume(Policy::PasswordReset, "ama@example.com")
            .await
            .allowed
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn every_counter_expires_and_does_not_store_the_identity() {
    let (_valkey, url) = valkey().await;
    let limiter = RateLimiter::new(&url).unwrap();
    limiter.consume(Policy::SignUp, "203.0.113.5").await;

    let mut connection = redis::Client::open(url.as_str())
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let keys: Vec<String> = connection.keys("ryokai:ratelimit:*").await.unwrap();
    assert_eq!(keys, [RateLimiter::key(Policy::SignUp, "203.0.113.5")]);
    assert!(
        !keys[0].contains("203.0.113.5"),
        "the identity is hashed, not stored"
    );
    let ttl: i64 = connection.ttl(&keys[0]).await.unwrap();
    assert!(ttl > 0 && ttl <= i64::try_from(Policy::SignUp.window_seconds()).unwrap());
}

#[tokio::test]
#[serial_test::file_serial]
async fn resetting_clears_the_counter() {
    let (_valkey, url) = valkey().await;
    let limiter = RateLimiter::new(&url).unwrap();
    for _ in 0..=Policy::SignIn.limit() {
        limiter.consume(Policy::SignIn, "ama@example.com").await;
    }
    limiter.reset(Policy::SignIn, "ama@example.com").await;
    let decision = limiter.consume(Policy::SignIn, "ama@example.com").await;
    assert!(decision.allowed);
    assert_eq!(decision.remaining, Policy::SignIn.limit() - 1);
}

#[tokio::test]
async fn an_unreachable_valkey_fails_closed_for_credentials_and_open_for_the_rest() {
    let limiter = RateLimiter::new("redis://127.0.0.1:1").unwrap();
    for policy in [
        Policy::SignIn,
        Policy::SignUp,
        Policy::PasswordReset,
        Policy::EmailVerification,
    ] {
        let decision = limiter.consume(policy, "anyone").await;
        assert!(!decision.allowed, "{policy:?} must fail closed");
        assert_eq!(decision.retry_after_seconds, policy.window_seconds());
    }
    for policy in [Policy::Refresh, Policy::Mutation] {
        assert!(
            limiter.consume(policy, "anyone").await.allowed,
            "{policy:?} must fail open"
        );
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_application_registers_a_limiter_that_fails_closed_without_valkey() {
    let app = support::TestApp::boot().await;
    let limiter = RateLimiter::from_context(app.ctx());
    assert!(
        !limiter
            .consume(Policy::SignIn, "ama@example.com")
            .await
            .allowed
    );
    assert!(limiter.consume(Policy::Refresh, "a session").await.allowed);
}
