//! Request rate limiting in Valkey.
//!
//! Deliberately not in process memory. An in-memory limiter resets whenever the
//! process restarts and counts separately in every replica, so "eight attempts per
//! fifteen minutes" silently becomes eight per replica per restart, which is not a
//! limit.

use std::{sync::Arc, time::Duration};

use loco_rs::{app::AppContext, config::QueueConfig};

use redis::{AsyncConnectionConfig, Client, RedisResult, Script, aio::MultiplexedConnection};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

/// How long to wait for Valkey before applying a policy's fallback. Short, because a
/// sign-in should not hang on a dependency that is down.
const TIMEOUT: Duration = Duration::from_millis(500);

/// Increment and expire as one atomic step. As two commands, a crash or a slow
/// network between them can leave a key with no TTL, which locks that identity out
/// forever.
const CONSUME: &str = r"
local current = redis.call('INCR', KEYS[1])
if current == 1 then
  redis.call('EXPIRE', KEYS[1], ARGV[1])
end
return { current, redis.call('TTL', KEYS[1]) }
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// Keyed by normalized email, so one person's guesses cannot lock out a shared
    /// office address.
    SignIn,
    /// Keyed by client IP.
    SignUp,
    /// Keyed by normalized email.
    PasswordReset,
    /// Keyed by user id.
    EmailVerification,
    Refresh,
    Mutation,
    /// Keyed by the inviting user's id. Every invitation sends mail to an address
    /// the inviter chose, so this caps how much of that one account can send.
    Invitation,
    /// Keyed by client IP. Anyone may ask, and each request adds a row.
    PriceAlert,
}

impl Policy {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SignIn => "sign_in",
            Self::SignUp => "sign_up",
            Self::PasswordReset => "password_reset",
            Self::EmailVerification => "email_verification",
            Self::Refresh => "refresh",
            Self::Mutation => "mutation",
            Self::Invitation => "invitation",
            Self::PriceAlert => "price_alert",
        }
    }

    /// Attempts allowed inside one window.
    #[must_use]
    pub const fn limit(self) -> u64 {
        match self {
            Self::SignIn => 8,
            Self::SignUp | Self::EmailVerification | Self::PriceAlert => 5,
            Self::PasswordReset => 4,
            Self::Refresh => 120,
            Self::Mutation => 300,
            Self::Invitation => 20,
        }
    }

    #[must_use]
    pub const fn window_seconds(self) -> u64 {
        match self {
            Self::SignIn => 15 * 60,
            Self::SignUp
            | Self::PasswordReset
            | Self::EmailVerification
            | Self::Refresh
            | Self::Invitation
            | Self::PriceAlert => 60 * 60,
            Self::Mutation => 60,
        }
    }

    /// Whether to allow the request when Valkey cannot be reached.
    ///
    /// Anything that guards credentials fails closed: losing the limiter must not
    /// quietly open a credential-stuffing path, and Valkey is already a hard
    /// dependency of the control plane. High-volume, low-risk traffic fails open.
    #[must_use]
    pub const fn allows_when_unavailable(self) -> bool {
        matches!(self, Self::Refresh | Self::Mutation)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub allowed: bool,
    pub remaining: u64,
    pub retry_after_seconds: u64,
}

pub struct RateLimiter {
    /// `None` when no Valkey is configured; every policy then applies its fallback.
    client: Option<Client>,
    connection: Mutex<Option<MultiplexedConnection>>,
}

impl RateLimiter {
    /// Prepares a limiter. No connection is made until the first request, so a
    /// Valkey outage at boot degrades to each policy's fallback rather than a crash.
    ///
    /// # Errors
    ///
    /// Returns an error if the URL cannot be parsed.
    pub fn new(url: &str) -> RedisResult<Self> {
        Ok(Self {
            client: Some(Client::open(url)?),
            connection: Mutex::new(None),
        })
    }

    /// A limiter with no Valkey behind it: behaves exactly as during an outage, so
    /// a missing configuration can never mean "no limits".
    #[must_use]
    pub fn unavailable() -> Self {
        Self {
            client: None,
            connection: Mutex::new(None),
        }
    }

    /// Builds the limiter from the application's Valkey configuration, the same
    /// instance the job queue uses.
    #[must_use]
    pub fn from_config(queue: Option<&QueueConfig>) -> Self {
        match queue {
            Some(QueueConfig::Redis(redis)) => Self::new(&redis.uri).unwrap_or_else(|error| {
                tracing::error!(%error, "invalid Valkey URL; rate limits will fail closed");
                Self::unavailable()
            }),
            _ => Self::unavailable(),
        }
    }

    /// The limiter registered at boot.
    ///
    /// # Panics
    ///
    /// Panics if the application did not register one, which is a boot bug.
    #[must_use]
    pub fn from_context(ctx: &AppContext) -> Arc<Self> {
        ctx.shared_store
            .get::<Arc<Self>>()
            .expect("the rate limiter is registered in after_context")
    }

    /// The Valkey key for a counter. The identity is hashed so emails and addresses
    /// are not kept in the cache in the clear.
    #[must_use]
    pub fn key(policy: Policy, identity: &str) -> String {
        let digest = Sha256::digest(identity.as_bytes());
        let hex: String = digest[..16]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        format!("ryokai:ratelimit:{}:{hex}", policy.name())
    }

    /// Counts one attempt by `identity` under `policy`.
    pub async fn consume(&self, policy: Policy, identity: &str) -> Decision {
        match self.count(policy, identity).await {
            Ok((count, ttl)) => Decision {
                allowed: count <= policy.limit(),
                remaining: policy.limit().saturating_sub(count),
                retry_after_seconds: u64::try_from(ttl)
                    .ok()
                    .filter(|ttl| *ttl > 0)
                    .unwrap_or(policy.window_seconds()),
            },
            Err(error) => {
                tracing::warn!(
                    policy = policy.name(),
                    allowed = policy.allows_when_unavailable(),
                    %error,
                    "rate limiter unavailable; applying fallback"
                );
                self.forget_connection().await;
                if policy.allows_when_unavailable() {
                    Decision {
                        allowed: true,
                        remaining: policy.limit(),
                        retry_after_seconds: 0,
                    }
                } else {
                    Decision {
                        allowed: false,
                        remaining: 0,
                        retry_after_seconds: policy.window_seconds(),
                    }
                }
            }
        }
    }

    /// Clears a counter after a legitimate success, so one earlier mistake costs
    /// nothing later. Best effort.
    pub async fn reset(&self, policy: Policy, identity: &str) {
        if let Ok(mut connection) = self.connection().await {
            let deleted: RedisResult<()> = redis::cmd("DEL")
                .arg(Self::key(policy, identity))
                .query_async(&mut connection)
                .await;
            if deleted.is_err() {
                self.forget_connection().await;
            }
        }
    }

    async fn count(&self, policy: Policy, identity: &str) -> RedisResult<(u64, i64)> {
        let mut connection = self.connection().await?;
        Script::new(CONSUME)
            .key(Self::key(policy, identity))
            .arg(policy.window_seconds())
            .invoke_async(&mut connection)
            .await
    }

    async fn connection(&self) -> RedisResult<MultiplexedConnection> {
        let Some(client) = self.client.as_ref() else {
            return Err(redis::RedisError::from((
                redis::ErrorKind::Io,
                "no Valkey configured",
            )));
        };
        let mut slot = self.connection.lock().await;
        if let Some(connection) = slot.as_ref() {
            return Ok(connection.clone());
        }
        let config = AsyncConnectionConfig::new()
            .set_connection_timeout(Some(TIMEOUT))
            .set_response_timeout(Some(TIMEOUT));
        let connection = client
            .get_multiplexed_async_connection_with_config(&config)
            .await?;
        *slot = Some(connection.clone());
        Ok(connection)
    }

    /// Drops a connection that failed, so the next request reconnects.
    async fn forget_connection(&self) {
        *self.connection.lock().await = None;
    }
}
