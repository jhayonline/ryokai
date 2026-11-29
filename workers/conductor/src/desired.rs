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

    /// The one the customer chose as canonical, if they chose one.
    ///
    /// Everything else redirects to it. Without a canonical name an application
    /// served on both an apex and its `www` is two sites to a search engine and two
    /// cookie origins to a browser — and the customer finds that out from their
    /// analytics rather than from us.
    pub primary_hostname: Option<String>,

    /// Empty string means no HTTP readiness probe.
    pub health_check_path: String,
    /// The page a check of this revision must answer, which tests what the customer's
    /// code depends on. Empty to check only that it starts.
    pub release_check_path: String,
    pub sleep_eligible: bool,
    pub idle_threshold_seconds: i32,

    /// The release being checked. Nothing is switched to it yet.
    pub check: Option<Check>,

    /// Whether it must not sleep for now, although it may otherwise. See
    /// [`crate::store::Store::desired_environments`].
    pub keep_awake: bool,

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

    /// Which set `env_vars` is. Sets are never edited, so it names their contents.
    pub variables_id: Option<Uuid>,

    /// Which of its managed datastores are ready, as a stable stamp; empty when none
    /// are. One being removed stays in it until its connection string is gone. A connection string reaches a pod only when the pod starts, so this goes
    /// on the pod template: a database becoming ready, or going away, changes it and
    /// the pods roll with the new variables instead of waiting for the next deploy.
    pub datastores: String,

    /// When a customer last retried a rollback that had not started, as a stable
    /// stamp; empty if never. On the pod template for the same reason: the revision is
    /// unchanged, so nothing else would give them fresh pods.
    pub restart: String,
}

/// A release being checked, and what its private copy uses in place of the real thing.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub deployment_id: Uuid,
    /// The environment as it would be with the revision the copy runs: the release's,
    /// then, once that has passed, [`Self::previous_revision_id`].
    pub release: Box<Environment>,
    /// The managed datastores its application would use. The copy never gets these.
    pub datastores: Vec<Datastore>,
    /// Whether the copy's own are ready for it to use.
    pub data_ready: bool,
    /// The live revision, once it is to be tried on the data the release changed.
    pub previous_revision_id: Option<Uuid>,
    /// The customer's values for checks only.
    pub values: BTreeMap<String, String>,
}

/// A managed datastore, as its application knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datastore {
    /// The variable its connection string arrives as.
    pub variable: String,
    pub database_name: String,
    pub role_name: String,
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

    /// The canonical name, when the customer has chosen one.
    #[must_use]
    pub fn canonical_hostname(&self) -> Option<&str> {
        self.primary_hostname.as_deref()
    }

    /// The custom names this environment answers on directly.
    ///
    /// Everything except the ones that redirect. With no canonical name chosen every
    /// verified name is served as itself, which is the right default: a customer who
    /// has not expressed a preference should not have the platform inventing one and
    /// silently redirecting half their traffic.
    #[must_use]
    pub fn serving_hostnames(&self) -> Vec<String> {
        match self.canonical_hostname() {
            None => self.custom_hostnames.clone(),
            Some(canonical) => self
                .custom_hostnames
                .iter()
                .filter(|hostname| hostname.as_str() == canonical)
                .cloned()
                .collect(),
        }
    }

    /// The custom names that redirect to the canonical one.
    #[must_use]
    pub fn redirecting_hostnames(&self) -> Vec<String> {
        match self.canonical_hostname() {
            None => Vec::new(),
            Some(canonical) => self
                .custom_hostnames
                .iter()
                .filter(|hostname| hostname.as_str() != canonical)
                .cloned()
                .collect(),
        }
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    /// Only the fields these rules read. The rest of an environment is irrelevant to
    /// which of its names is canonical, and filling it in would obscure that.
    fn with(names: &[&str], primary: Option<&str>) -> Environment {
        Environment {
            workspace_id: Uuid::nil(),
            workspace_slug: String::new(),
            project_slug: String::new(),
            environment_id: Uuid::nil(),
            environment_name: String::new(),
            revision_id: Uuid::nil(),
            revision_version: 1,
            image_ref: String::new(),
            custom_hostnames: names.iter().map(|name| (*name).to_owned()).collect(),
            primary_hostname: primary.map(str::to_owned),
            health_check_path: String::new(),
            sleep_eligible: false,
            idle_threshold_seconds: 60,
            suspended: false,
            processes: Vec::new(),
            env_vars: None,
            variables_id: None,
            release_check_path: String::new(),
            check: None,
            keep_awake: false,
            datastores: String::new(),
            restart: String::new(),
        }
    }

    #[test]
    fn with_no_canonical_name_everything_is_served() {
        // A customer who has expressed no preference should not have the platform
        // inventing one and silently redirecting half their traffic.
        let environment = with(&["a.example.com", "b.example.com"], None);

        assert_eq!(environment.serving_hostnames().len(), 2);
        assert!(environment.redirecting_hostnames().is_empty());
    }

    #[test]
    fn choosing_one_sends_the_rest_to_it() {
        let environment = with(&["example.com", "www.example.com"], Some("example.com"));

        assert_eq!(environment.serving_hostnames(), vec!["example.com"]);
        assert_eq!(environment.redirecting_hostnames(), vec!["www.example.com"]);
    }

    #[test]
    fn the_canonical_name_never_redirects_to_itself() {
        // The loop this prevents is the obvious one, and its symptom is a browser
        // reporting too many redirects on the name the customer most cares about.
        let environment = with(&["example.com"], Some("example.com"));

        assert!(environment.redirecting_hostnames().is_empty());
    }
}
