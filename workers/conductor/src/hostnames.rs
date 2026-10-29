//! Proving that a customer owns the domain they claimed.
//!
//! They put a token in a TXT record; this looks for it. Until it is found the
//! platform will not serve the name at all, which is what stops one customer adding
//! a hostname another is already using and having it activate the moment DNS happens
//! to point here.
//!
//! It lives in the controller because a verified hostname is part of an environment's
//! desired state — the thing this process exists to turn into cluster objects — and a
//! separate worker would need the same database, the same loop and the same
//! environment list to do one extra query.
//!
//! The decision is separated from the lookup on purpose. What to conclude from a set
//! of TXT values is a rule worth testing; asking the internet is not.

use anyhow::{Context, Result};
use hickory_resolver::TokioResolver;
use hickory_resolver::config::{ResolverConfig, ResolverOpts};
use hickory_resolver::name_server::TokioConnectionProvider;
use hickory_resolver::proto::rr::rdata::TXT;
use std::net::SocketAddr;
use std::time::Duration;

/// Where the platform stops looking.
///
/// Three days, because registrars are slow and some are very slow, and a customer who
/// added the record correctly on a Friday should not find the claim abandoned by
/// Monday. Failing is recoverable — the token never changes, so asking again is free
/// — but a claim that fails on its first miss would fail for almost everybody, since
/// nobody's DNS has propagated a second after they clicked save.
pub const GIVE_UP_AFTER: Duration = Duration::from_secs(72 * 60 * 60);

/// What the platform concluded this time round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The token was found. The name is theirs.
    Verified,
    /// Not found yet, and not long enough to worry.
    StillLooking,
    /// Looked for long enough. The reason says what was looked for and where.
    GaveUp(String),
}

/// What to make of the TXT records found at the challenge name.
///
/// A domain can carry many TXT records at one name — verification tokens for several
/// services commonly pile up at the same label — so this looks for the token among
/// them rather than expecting it to be the only one. Insisting on a sole record would
/// mean telling customers to delete another platform's proof to add ours.
#[must_use]
pub fn assess(found: &[String], token: &str, looked_for: Duration, challenge: &str) -> Verdict {
    // Trimmed because resolvers and panels disagree about surrounding quotes, and a
    // customer who pasted the value with them should not be told it is wrong.
    if found
        .iter()
        .any(|value| value.trim().trim_matches('"') == token)
    {
        return Verdict::Verified;
    }

    if looked_for < GIVE_UP_AFTER {
        return Verdict::StillLooking;
    }

    // The reason names what was looked for and what was there instead, because "could
    // not verify" sends somebody back to a control panel with nothing to compare.
    let reason = if found.is_empty() {
        format!("No TXT record found at {challenge} after three days of looking.")
    } else {
        format!(
            "A TXT record exists at {challenge} but none of its {} values matched. \
             Check the value was copied whole.",
            found.len()
        )
    };

    Verdict::GaveUp(reason)
}

/// The name a hostname's proof lives at.
///
/// Scoped to the name being claimed rather than sitting at the domain root, so two
/// subdomains of one domain are two separate proofs. A single root challenge would
/// let a claim on `shop.example.com` be satisfied by the token for
/// `www.example.com`, which is one customer's proof answering for another's claim
/// when the two are in different workspaces.
#[must_use]
pub fn challenge_name(hostname: &str) -> String {
    format!("_ryokai-challenge.{hostname}")
}

/// Builds the resolver the platform looks with.
///
/// Given explicit servers it uses those; given none it takes the host's own
/// configuration. Explicit ones matter in the cluster, where the pod's resolver is
/// CoreDNS — which answers for cluster-internal names first and caches aggressively,
/// neither of which is what you want when the question is about somebody's public
/// zone.
///
/// Caching is switched off for the same reason. A customer who adds the record and
/// then waits for us is already waiting on their registrar and on the zone's negative
/// TTL; a third cache of our own between them and success is time nobody can explain.
pub fn resolver(servers: &[SocketAddr]) -> Result<TokioResolver> {
    let mut options = ResolverOpts::default();
    options.cache_size = 0;
    options.attempts = 2;
    options.timeout = Duration::from_secs(5);

    let config = if servers.is_empty() {
        hickory_resolver::system_conf::read_system_conf()
            .context("reading the system resolver configuration")?
            .0
    } else {
        let mut config = ResolverConfig::new();

        for server in servers {
            config.add_name_server(hickory_resolver::config::NameServerConfig::new(
                *server,
                hickory_resolver::proto::xfer::Protocol::Udp,
            ));
        }

        config
    };

    Ok(
        TokioResolver::builder_with_config(config, TokioConnectionProvider::default())
            .with_options(options)
            .build(),
    )
}

/// The TXT values at a name, or none if there are none.
///
/// A missing name and a name with no TXT records are the same answer here. They are
/// different in DNS and identical to a customer, who has not yet added the record
/// either way.
pub async fn lookup_txt(resolver: &TokioResolver, name: &str) -> Result<Vec<String>> {
    let response = match resolver.txt_lookup(name).await {
        Ok(response) => response,
        Err(error) if error.is_no_records_found() => return Ok(Vec::new()),
        Err(error) => return Err(error).context("looking up a TXT record"),
    };

    Ok(response
        .iter()
        .map(|record: &TXT| {
            // A TXT record is a list of strings, each at most 255 bytes, and a long
            // value arrives split across them. Joined without a separator because
            // that is how the value was sent — treating each chunk as its own value
            // would fail every token longer than 255 characters.
            record
                .iter()
                .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
                .collect::<String>()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    const FRESH: Duration = Duration::from_secs(60);
    const STALE: Duration = Duration::from_secs(80 * 60 * 60);

    #[test]
    fn the_token_is_found_among_other_peoples() {
        // Verification tokens pile up at one label. Insisting on a sole record would
        // mean asking a customer to delete another platform's proof to add ours.
        let found = vec![
            "google-site-verification=abc".to_owned(),
            "ryokai-token-xyz".to_owned(),
            "v=spf1 include:example.com ~all".to_owned(),
        ];

        assert_eq!(
            assess(&found, "ryokai-token-xyz", FRESH, "_x"),
            Verdict::Verified
        );
    }

    #[test]
    fn quotes_around_the_value_do_not_count_against_it() {
        // Zone files quote TXT values and some panels show them quoted, so a customer
        // who pastes what they see should not be told it is wrong.
        let found = vec!["\"ryokai-token-xyz\"".to_owned()];

        assert_eq!(
            assess(&found, "ryokai-token-xyz", FRESH, "_x"),
            Verdict::Verified
        );
    }

    #[test]
    fn nothing_found_yet_is_not_a_failure() {
        // Nobody's DNS has propagated a second after they click save. A claim that
        // failed on its first miss would fail for almost everybody.
        assert_eq!(assess(&[], "tok", FRESH, "_x"), Verdict::StillLooking);
    }

    #[test]
    fn looking_for_three_days_is_long_enough() {
        let Verdict::GaveUp(reason) = assess(&[], "tok", STALE, "_ryokai-challenge.example.com")
        else {
            panic!("expected to give up");
        };

        // The reason names where it looked, because "could not verify" sends somebody
        // back to a control panel with nothing to compare against.
        assert!(reason.contains("_ryokai-challenge.example.com"));
    }

    #[test]
    fn a_record_that_is_there_but_wrong_says_so() {
        let found = vec!["ryokai-token-TYPO".to_owned()];

        let Verdict::GaveUp(reason) = assess(&found, "ryokai-token-xyz", STALE, "_x") else {
            panic!("expected to give up");
        };

        // Different advice entirely from "no record found": one means the registrar
        // never took it, the other means the value was mistyped or truncated.
        assert!(reason.contains("none of its"));
        assert!(!reason.contains("No TXT record"));
    }

    #[test]
    fn a_found_token_beats_the_clock() {
        // A customer who added the record on day four is verified, not refused for
        // having been slow.
        assert_eq!(
            assess(&["tok".to_owned()], "tok", STALE, "_x"),
            Verdict::Verified
        );
    }

    #[test]
    fn the_challenge_is_scoped_to_the_name_claimed() {
        assert_eq!(
            challenge_name("shop.example.com"),
            "_ryokai-challenge.shop.example.com"
        );

        // Two subdomains of one domain are two separate proofs. A single root
        // challenge would let one claim satisfy another's, across workspaces.
        assert_ne!(
            challenge_name("shop.example.com"),
            challenge_name("www.example.com")
        );
    }
}
