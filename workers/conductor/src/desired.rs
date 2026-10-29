//! What the database says should be running.
//!
//! Assembled by the store from a revision and everything it points at, then handed to
//! `objects` as a plain value. Keeping it a value — no database handle, no Kubernetes
//! client — is what lets the object-building logic be tested without either.

use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct Environment {
    pub workspace_id: Uuid,
    pub workspace_slug: String,
    pub project_slug: String,
    pub environment_id: Uuid,
    pub environment_name: String,

    pub revision_id: Uuid,
    pub revision_version: i32,

    /// Digest-pinned, as the schema insists.
    pub image_ref: String,

    /// Custom domains this environment serves, verified ones only.
    ///
    /// Unverified names are absent rather than present and broken. An Ingress rule for
    /// a name nobody proved they own would have this cluster answering for somebody
    /// else's domain the moment its DNS happened to point here, which is a hostname
    /// takeover rather than a pending state.
    pub custom_hostnames: Vec<String>,

    /// Empty string means no HTTP readiness probe.
    pub health_check_path: String,
    pub sleep_eligible: bool,
    pub idle_threshold_seconds: i32,

    /// Stopped for a zero balance or a spending limit.
    ///
    /// Everything the environment owns stays; only the pods go. It is deliberately
    /// not the same thing as sleeping: a sleeping application wakes on a request,
    /// and a suspended one must not — being woken by traffic is exactly what an
    /// unpaid wallet should not pay for.
    pub suspended: bool,

    pub processes: Vec<Process>,

    /// Decrypted here and nowhere else. None when the environment has no variables.
    pub env_vars: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub process_type: String,
    /// Empty string keeps the image's own command.
    pub command: String,
    pub size: String,
    pub replica_floor: i32,
    pub replica_ceiling: i32,
}

impl Environment {
    /// The process that serves HTTP, if there is one.
    #[must_use]
    pub fn web(&self) -> Option<&Process> {
        self.processes.iter().find(|p| p.process_type == "web")
    }

    /// Whether this environment's web process is left to sleep.
    ///
    /// When it is, KEDA owns the replica count and the controller must not set one:
    /// the add-on creates an autoscaler against this Deployment, and a controller
    /// that kept writing `replicas: 1` on every pass would spend all day undoing it.
    #[must_use]
    pub fn web_sleeps(&self) -> bool {
        !self.suspended
            && self.sleep_eligible
            && self.web().is_some_and(|process| process.replica_floor == 0)
    }

    /// Replicas the controller should ask for, when it is the one asking.
    ///
    /// Zero while suspended: the pods go and everything else stays, which is what
    /// makes a missed payment recoverable rather than destructive.
    ///
    /// Otherwise the floor, except that a floor of zero on a sleep-eligible process
    /// means the sleeper owns the number — and `replicas_for` returns `None` there so
    /// the field is left out of the Deployment entirely.
    #[must_use]
    pub fn replicas_for(&self, process: &Process) -> Option<i32> {
        if self.suspended {
            return Some(0);
        }

        if self.sleep_eligible && process.process_type == "web" && process.replica_floor == 0 {
            // KEDA's autoscaler owns it. Writing a number here would fight it.
            return None;
        }

        Some(process.replica_floor.max(1))
    }
}
