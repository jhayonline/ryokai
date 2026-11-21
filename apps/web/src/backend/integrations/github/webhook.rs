//! GitHub's webhooks: checking the signature and reading the payload.
//!
//! The signature check is the whole security model of the endpoint. It is a public
//! URL that causes builds to run, and an unverified handler would let anyone spend a
//! customer's build minutes, and in a billing system, their money.

use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;

/// Checks `X-Hub-Signature-256` against the raw body.
///
/// The raw bytes, never a re-serialized value: serializing a parsed body does not
/// reproduce the exact bytes GitHub signed, so a handler that parses first can never
/// verify anything. `verify_slice` compares in constant time, and a wrong length is a
/// plain `false`.
#[must_use]
pub fn signature_is_valid(secret: &str, body: &[u8], header: Option<&str>) -> bool {
    let Some(presented) = header.and_then(|value| value.strip_prefix("sha256=")) else {
        return false;
    };
    let Ok(presented) = hex::decode(presented) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    mac.verify_slice(&presented).is_ok()
}

/// A delivery worth handing to the builder, flattened to the `git_events` columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitEvent {
    pub event_name: String,
    pub installation_id: String,
    pub repository_id: String,
    pub full_name: String,
    /// Branch name, without `refs/heads/`.
    pub branch: String,
    pub commit: String,
    /// The first line of the commit message, or the pull request's title.
    pub message: String,
    pub pull_request_number: Option<i32>,
    /// The pull request action. Empty for a push.
    pub action: String,
    /// Whether a pull request comes from a fork. A fork's branch is code someone
    /// outside the workspace wrote, and building it with this workspace's secrets is
    /// how preview environments leak credentials; the builder refuses it.
    pub from_fork: bool,
}

/// The pull request actions a preview environment responds to. GitHub sends a dozen
/// more (labeled, assigned, review requested), and storing them would fill the table
/// with rows the builder only has to skip.
const PULL_REQUEST_ACTIONS: [&str; 4] = ["opened", "reopened", "synchronize", "closed"];

/// The event worth recording, or `None` for anything the builder would ignore.
///
/// Unknown and uninteresting events are `None` rather than an error: GitHub sends
/// everything the app subscribes to, and a 500 teaches it to retry.
#[must_use]
pub fn parse(event_name: &str, payload: &Value) -> Option<GitEvent> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let id = |value: &Value| value.as_u64().map(|id| id.to_string()).unwrap_or_default();
    let installation_id = id(&payload["installation"]["id"]);
    let repository = &payload["repository"];
    let repository_id = id(&repository["id"]);
    let full_name = text(&repository["full_name"]);
    if installation_id.is_empty() || repository_id.is_empty() || full_name.is_empty() {
        return None;
    }

    match event_name {
        "push" => {
            let reference = text(&payload["ref"]);
            // Tags and other refs are not branches, and deploying one would surprise.
            let branch = reference.strip_prefix("refs/heads/")?.to_owned();
            let commit = text(&payload["after"]);
            if payload["deleted"].as_bool() == Some(true) || is_empty_commit(&commit) {
                return None;
            }
            let message = first_line(&text(&payload["head_commit"]["message"]));
            Some(GitEvent {
                event_name: event_name.to_owned(),
                installation_id,
                repository_id,
                full_name,
                branch,
                commit,
                message,
                pull_request_number: None,
                action: String::new(),
                from_fork: false,
            })
        }
        "pull_request" => {
            let action = text(&payload["action"]);
            if !PULL_REQUEST_ACTIONS.contains(&action.as_str()) {
                return None;
            }
            let pull = &payload["pull_request"];
            let number = pull["number"]
                .as_u64()
                .and_then(|n| i32::try_from(n).ok())?;
            let branch = text(&pull["head"]["ref"]);
            if branch.is_empty() || number == 0 {
                return None;
            }
            // Ids rather than names: a fork can be renamed to match, an id cannot. A
            // missing head repository (a deleted fork) counts as a fork.
            let head_repository = pull["head"]["repo"]["id"].as_u64();
            let from_fork =
                head_repository.is_none_or(|head| Some(head) != repository["id"].as_u64());
            Some(GitEvent {
                event_name: event_name.to_owned(),
                installation_id,
                repository_id,
                full_name,
                branch,
                commit: text(&pull["head"]["sha"]),
                message: first_line(&text(&pull["title"])),
                pull_request_number: Some(number),
                action,
                from_fork,
            })
        }
        _ => None,
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_owned()
}

/// GitHub sends a commit of all zeroes for a deleted branch.
fn is_empty_commit(commit: &str) -> bool {
    commit.is_empty() || commit.bytes().all(|byte| byte == b'0')
}
