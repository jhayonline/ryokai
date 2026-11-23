//! Configuration, read once at startup.
//!
//! A controller that discovers a missing setting on its fiftieth reconcile has
//! already half-applied something. Everything it needs is required up front.

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

#[derive(Debug, Clone)]
pub struct Config {
    /// Connects as ryokai_conductor, which reads across workspaces by design.
    pub database_url: String,

    /// Environments in other regions belong to other controllers.
    pub region: String,
    /// Where to send DNS questions about customers' domains.
    ///
    /// Empty means the host's own configuration, which is right in development. In
    /// the cluster it is set explicitly, because the pod's resolver is CoreDNS.
    pub dns_resolvers: Vec<std::net::SocketAddr>,

    /// Hostnames are built under this.
    pub base_domain: String,

    /// Ingress class the tenant Ingress objects ask for.
    pub ingress_class: String,

    /// The cert-manager ClusterIssuer custom hostnames get certificates from.
    ///
    /// The local CA in development and an ACME issuer on real infrastructure. Putting
    /// it behind a name means the objects that consume it do not change between the
    /// two, which is the reason the issuers are ClusterIssuers in the first place.
    pub certificate_issuer: String,

    /// 32 bytes, for AES-256-GCM. Decrypts secret bundles; held nowhere else.
    pub secret_key: [u8; 32],

    pub reconcile_interval_seconds: u64,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let secret_key = {
            let raw = required("RYOKAI_SECRET_KEY")?;
            let bytes = BASE64
                .decode(raw.trim())
                .context("RYOKAI_SECRET_KEY is not valid base64")?;

            // Checked rather than padded. A short key silently weakens every secret
            // the platform holds, and padding one to length hides that forever.
            let Ok(key) = <[u8; 32]>::try_from(bytes.as_slice()) else {
                bail!(
                    "RYOKAI_SECRET_KEY must decode to exactly 32 bytes, got {}. \
                     Generate one with: head -c 32 /dev/urandom | base64 -w0",
                    bytes.len()
                );
            };
            key
        };

        Ok(Self {
            database_url: required("RYOKAI_CONDUCTOR_DATABASE_URL")?,
            region: optional("RYOKAI_REGION", "accra-1"),
            dns_resolvers: optional("RYOKAI_DNS_RESOLVERS", "")
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(|entry| {
                    entry
                        .parse()
                        .with_context(|| format!("RYOKAI_DNS_RESOLVERS has a bad address: {entry}"))
                })
                .collect::<Result<Vec<_>>>()?,
            base_domain: optional("RYOKAI_BASE_DOMAIN", "ryokai.localhost"),
            ingress_class: optional("RYOKAI_INGRESS_CLASS", "traefik"),
            certificate_issuer: optional("RYOKAI_CERTIFICATE_ISSUER", "ryokai-ca"),
            secret_key,
            reconcile_interval_seconds: optional("RYOKAI_RECONCILE_SECONDS", "10")
                .parse()
                .context("RYOKAI_RECONCILE_SECONDS must be a whole number of seconds")?,
        })
    }
}

fn required(name: &str) -> Result<String> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => bail!("{name} is not set"),
    }
}

fn optional(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}
