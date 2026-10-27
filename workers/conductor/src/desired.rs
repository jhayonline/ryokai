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

    /// Empty string means no HTTP readiness probe.
    pub health_check_path: String,
    pub sleep_eligible: bool,
    pub idle_threshold_seconds: i32,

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

    /// Replicas the controller should ask for right now.
    ///
    /// The floor, except that a floor of zero means the process is allowed to sleep
    /// and something else — the sleeper, in a later phase — owns the decision. Until
    /// that exists, a sleep-eligible process is started once so an environment is
    /// never deployed into permanent silence.
    #[must_use]
    pub fn initial_replicas(&self, process: &Process) -> i32 {
        if process.replica_floor > 0 {
            process.replica_floor
        } else {
            1
        }
    }
}
