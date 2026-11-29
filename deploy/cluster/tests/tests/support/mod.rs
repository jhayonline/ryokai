//! One customer's app, the platform that runs it, and a visitor to it.

// Each test file uses only part of this.
#![allow(dead_code)]

use std::{
    future::Future,
    path::PathBuf,
    process::{Output, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use tokio::{
    process::{Child, Command},
    task::JoinHandle,
};
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

/// The development key, which the controller is given below.
const SECRET_KEY: &[u8; 32] = b"ryokai-local-development-key-001";
const SECRET_KEY_BASE64: &str = "cnlva2FpLWxvY2FsLWRldmVsb3BtZW50LWtleS0wMDE=";

/// Where the cluster's ingress is published; see `deploy/cluster/k3d.yaml`.
const HTTPS_PORT: u16 = 9443;
const BASE_DOMAIN: &str = "ryokai.test";
const DATABASE: &str = "127.0.0.1:55432/ryokai";

/// How long a release has to start. Short, because most tests wait for one that never
/// does; long enough for a pod that will.
pub const READINESS_SECONDS: u64 = 45;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

pub async fn kubectl(args: &[&str]) -> Output {
    Command::new(root().join(".bin/kubectl"))
        .args(["--context", "k3d-ryokai"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .expect("kubectl should run: deploy/cluster/toolchain.sh fetches it")
}

/// What kubectl printed, or an empty string if it failed, as for something not there.
pub async fn read(args: &[&str]) -> String {
    let output = kubectl(args).await;
    if output.status.success() {
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    } else {
        String::new()
    }
}

pub async fn apply(manifest: &str) {
    let path = std::env::temp_dir().join(format!("ryokai-{}.yaml", Uuid::new_v4()));
    std::fs::write(&path, manifest).unwrap();
    let output = kubectl(&["apply", "-f", path.to_str().unwrap()]).await;
    std::fs::remove_file(&path).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Waits for something to become true, and panics, naming it, if it never does.
pub async fn until<F: Future<Output = bool>>(
    what: &str,
    seconds: u64,
    mut condition: impl FnMut() -> F,
) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !condition().await {
        assert!(Instant::now() < deadline, "{what}: not within {seconds}s");
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// What a customer sets for their app.
pub struct App {
    pub may_sleep: bool,
    pub release_check_page: &'static str,
}

pub const ALWAYS_ON: App = App {
    may_sleep: false,
    release_check_page: "",
};

pub struct World {
    pub database: Client,
    pub environment: Uuid,
    workspace: Uuid,
    artifact: Uuid,
    profile: Uuid,
    ca: PathBuf,
    workers: Vec<Child>,
}

/// Clears up, so that one test's app does not take up the next one's room, or have its
/// pods stopped by the next one's controller, which takes any environment it does not
/// look after for one that is paused.
///
/// After a failure it first prints what the cluster made of the app. Not at the end of
/// the run, by when the events that explain it have been pushed out by later tests'.
impl Drop for World {
    fn drop(&mut self) {
        for worker in &mut self.workers {
            let _ = worker.start_kill();
        }

        let namespace = self.namespace();
        let kubectl = |args: &[&str]| {
            let _ = std::process::Command::new(root().join(".bin/kubectl"))
                .args(["--context", "k3d-ryokai"])
                .args(args)
                .stdin(Stdio::null())
                .status();
        };
        if std::thread::panicking() {
            println!("\n=== what the cluster made of {namespace}");
            for what in [
                "deployments,replicasets,pods,httpscaledobjects",
                "resourcequota",
            ] {
                kubectl(&["-n", &namespace, "get", what, "-o", "wide"]);
            }
            kubectl(&["-n", &namespace, "describe", "resourcequota"]);
            kubectl(&[
                "-n",
                &namespace,
                "get",
                "events",
                "--sort-by=.lastTimestamp",
            ]);
            println!("===\n");
        }
        kubectl(&["delete", "namespace", &namespace, "--wait=false"]);
        let _ = std::fs::remove_file(&self.ca);
    }
}

/// The names in a list. Nothing matching is an empty list, but failing to ask is not:
/// that would pass for pods having gone.
async fn names(namespace: &str, args: &[&str]) -> Vec<String> {
    let query = ["-o", "jsonpath={.items[*].metadata.name}"];
    let output = kubectl(&[&["-n", namespace, "get"], args, &query].concat()).await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

impl World {
    /// A new app, with nothing released yet, and a controller and release step of its
    /// own. They are given a region nothing else is in, so tests do not meet.
    pub async fn new(app: App) -> Self {
        assert!(
            kubectl(&["get", "--raw", "/readyz"]).await.status.success(),
            "there is no cluster: deploy/cluster/cluster.sh up cilium traefik certs sleeping"
        );
        let image = std::env::var("RYOKAI_TEST_IMAGE")
            .expect("RYOKAI_TEST_IMAGE: deploy/cluster/tests/app, as the cluster can pull it");
        let digest = image
            .split_once('@')
            .expect("pinned by digest")
            .1
            .to_owned();

        let (database, connection) =
            tokio_postgres::connect(&format!("postgresql://ryokai:ryokai@{DATABASE}"), NoTls)
                .await
                .expect("the database should be up, and migrated");
        tokio::spawn(connection);

        let [workspace, project, environment, artifact, profile] = [(); 5].map(|()| Uuid::new_v4());
        let region = format!("test-{}", &environment.to_string()[..8]);
        let slug = region.clone();
        let floor = i32::from(!app.may_sleep);
        database
            .batch_execute(&format!(
                "INSERT INTO workspaces (id, name, slug) VALUES ('{workspace}', 'Test', '{slug}');
                 INSERT INTO projects (id, workspace_id, name, slug)
                     VALUES ('{project}', '{workspace}', 'web', 'web');
                 INSERT INTO environments
                     (id, project_id, workspace_id, name, kind, branch, region, release_check_path)
                     VALUES ('{environment}', '{project}', '{workspace}', 'production',
                             'production', 'main', '{region}', '{}');
                 INSERT INTO artifacts (id, workspace_id, project_id, image_ref, image_digest)
                     VALUES ('{artifact}', '{workspace}', '{project}', '{image}', '{digest}');
                 INSERT INTO runtime_profiles
                     (id, workspace_id, health_check_path, sleep_eligible, idle_threshold_seconds)
                     VALUES ('{profile}', '{workspace}', '/', {}, 60);
                 INSERT INTO process_specs
                     (workspace_id, runtime_profile_id, process_type, command, size,
                      replica_floor, replica_ceiling)
                     VALUES ('{workspace}', '{profile}', 'web', '', 'nano', {floor}, 1);",
                app.release_check_page, app.may_sleep
            ))
            .await
            .unwrap();

        let ca = std::env::temp_dir().join(format!("ryokai-ca-{environment}.crt"));
        let certificate = read(&[
            "-n",
            "cert-manager",
            "get",
            "secret",
            "ryokai-local-ca",
            "-o",
            r#"go-template={{index .data "ca.crt" | base64decode}}"#,
        ])
        .await;
        std::fs::write(&ca, certificate).unwrap();

        let workers = ["conductor", "releaser"]
            .map(|name| {
                Command::new(root().join(format!("workers/target/debug/ryokai-{name}")))
                    .env(
                        format!("RYOKAI_{}_DATABASE_URL", name.to_uppercase()),
                        format!("postgresql://ryokai_{name}:ryokai@{DATABASE}"),
                    )
                    .env("RYOKAI_SECRET_KEY", SECRET_KEY_BASE64)
                    .env("RYOKAI_REGION", &region)
                    .env("RYOKAI_BASE_DOMAIN", BASE_DOMAIN)
                    .env("RYOKAI_RECONCILE_SECONDS", "2")
                    .env("RYOKAI_POLL_SECONDS", "2")
                    .env("RYOKAI_READINESS_SECONDS", READINESS_SECONDS.to_string())
                    .env("RYOKAI_METRICS_LISTEN", "127.0.0.1:0")
                    .kill_on_drop(true)
                    .spawn()
                    .unwrap_or_else(|error| panic!("{name} should be built: {error}"))
            })
            .into();

        Self {
            database,
            environment,
            workspace,
            artifact,
            profile,
            ca,
            workers,
        }
    }

    pub fn namespace(&self) -> String {
        format!("ryokai-env-{}", self.environment)
    }

    /// Reads from the app's namespace.
    pub async fn get(&self, args: &[&str]) -> String {
        let namespace = self.namespace();
        read(&[&["-n", namespace.as_str()], args].concat()).await
    }

    /// What a pod has printed. Empty if it is not running yet, or has gone; anything
    /// else that stops it being read is a failure, not a pod that printed nothing.
    pub async fn log_of(&self, pod: &str) -> String {
        let namespace = self.namespace();
        let output = kubectl(&["-n", &namespace, "logs", pod]).await;
        if output.status.success() {
            return String::from_utf8_lossy(&output.stdout).into_owned();
        }
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(
            error.contains("not found")
                || error.contains("NotFound")
                || error.contains("waiting to start")
                || error.contains("ContainerCreating"),
            "reading the log of {pod}: {error}"
        );
        String::new()
    }

    /// Saves the app's variables, as the settings page does: sealed, as a new version.
    pub async fn save_variables(&self, variables: &[(&str, &str)]) {
        let values: serde_json::Map<String, serde_json::Value> = variables
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).into()))
            .collect();
        let nonce = &Uuid::new_v4().into_bytes()[..12];
        let mut sealed = nonce.to_vec();
        sealed.extend(
            Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(SECRET_KEY))
                .encrypt(
                    Nonce::from_slice(nonce),
                    serde_json::to_vec(&values).unwrap().as_slice(),
                )
                .unwrap(),
        );
        self.database
            .execute(
                "INSERT INTO secret_bundles
                     (workspace_id, environment_id, version, encrypted_values, key_count)
                 SELECT $1, $2, coalesce(max(version), 0) + 1, $3, $4
                 FROM secret_bundles WHERE environment_id = $2",
                &[
                    &self.workspace,
                    &self.environment,
                    &sealed,
                    &i32::try_from(values.len()).unwrap(),
                ],
            )
            .await
            .unwrap();
    }

    /// Hands over a finished build, as the builder does, and returns its deployment.
    pub async fn deploy(&self) -> Uuid {
        self.database
            .query_one(
                "INSERT INTO deployments
                     (workspace_id, environment_id, trigger, status, source_branch,
                      artifact_id, runtime_profile_id, started_at)
                 VALUES ($1, $2, 'push', 'releasing', 'main', $3, $4, now())
                 RETURNING id",
                &[
                    &self.workspace,
                    &self.environment,
                    &self.artifact,
                    &self.profile,
                ],
            )
            .await
            .unwrap()
            .get(0)
    }

    /// Deploys, and waits for it to be live.
    pub async fn deploy_and_wait(&self) {
        let deployment = self.deploy().await;
        until("the deploy to go live", 240, || async {
            let (status, reason) = self.outcome(deployment).await;
            assert_ne!(status, "failed", "{reason}");
            status == "live"
        })
        .await;
    }

    /// A deployment's status, and why it failed.
    pub async fn outcome(&self, deployment: Uuid) -> (String, String) {
        let row = self
            .database
            .query_one(
                "SELECT status::text, coalesce(failure_reason, '') FROM deployments WHERE id = $1",
                &[&deployment],
            )
            .await
            .unwrap();
        (row.get(0), row.get(1))
    }

    /// Waits for a deployment to fail, and for anything tried in its place to as well.
    pub async fn wait_for_failure(&self, deployment: Uuid) -> String {
        until(
            "the release to be given up on",
            4 * READINESS_SECONDS,
            || async {
                assert_ne!(self.outcome(deployment).await.0, "live");
                self.database
                    .query_one(
                        "SELECT count(*) = 0 FROM deployments
                     WHERE environment_id = $1 AND status = 'releasing'",
                        &[&self.environment],
                    )
                    .await
                    .unwrap()
                    .get(0)
            },
        )
        .await;
        let (status, reason) = self.outcome(deployment).await;
        assert_eq!(status, "failed");
        reason
    }

    pub async fn active_version(&self) -> i32 {
        self.database
            .query_one(
                "SELECT r.version FROM environments e
                 JOIN revisions r ON r.id = e.active_revision_id WHERE e.id = $1",
                &[&self.environment],
            )
            .await
            .unwrap()
            .get(0)
    }

    pub async fn set_status(&self, status: &str) {
        self.database
            .execute(
                "UPDATE environments SET status = $2::text::environment_status WHERE id = $1",
                &[&self.environment, &status],
            )
            .await
            .unwrap();
    }

    /// The names of the pods that serve the site.
    pub async fn site_pods(&self) -> Vec<String> {
        self.pods("web").await
    }

    /// The names of the pods checking a release.
    pub async fn check_pods(&self) -> Vec<String> {
        self.pods("web-check").await
    }

    async fn pods(&self, process: &str) -> Vec<String> {
        let label = format!("ryokai.dev/process={process}");
        names(&self.namespace(), &["pods", "-l", &label]).await
    }

    /// The Secrets that hold sets of variables.
    pub async fn variable_secrets(&self) -> Vec<String> {
        let mut found = names(&self.namespace(), &["secrets"]).await;
        found.retain(|name| name.starts_with("env-vars"));
        found
    }

    /// Waits for a check's Deployment and pods to be gone.
    pub async fn wait_for_no_check(&self) {
        until("the check to be removed", 90, || async {
            self.check_pods().await.is_empty()
                && !names(&self.namespace(), &["deployments"])
                    .await
                    .contains(&"web-check".to_owned())
        })
        .await;
    }

    pub async fn visitor(&self) -> Visitor {
        let host: String = self
            .database
            .query_one(
                "SELECT hostname FROM environments WHERE id = $1",
                &[&self.environment],
            )
            .await
            .unwrap()
            .get(0);
        assert!(host.ends_with(BASE_DOMAIN), "{host:?}");
        Visitor {
            host,
            ca: self.ca.clone(),
        }
    }
}

/// Somebody visiting the site from outside the cluster, over HTTPS that is verified.
#[derive(Clone)]
pub struct Visitor {
    host: String,
    ca: PathBuf,
}

impl Visitor {
    /// What the site answers, or why it did not.
    pub async fn visit(&self) -> Result<String, String> {
        let output = Command::new("curl")
            .args(["--silent", "--show-error", "--fail", "--max-time", "60"])
            .arg("--resolve")
            .arg(format!("{}:{HTTPS_PORT}:127.0.0.1", self.host))
            .arg("--cacert")
            .arg(&self.ca)
            .arg(format!("https://{}:{HTTPS_PORT}/", self.host))
            .output()
            .await
            .expect("curl should run");
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).into_owned())
        }
    }

    pub async fn wait_for(&self, answer: &str) {
        until(&format!("the site to answer {answer:?}"), 120, || async {
            self.visit().await.as_deref() == Ok(answer)
        })
        .await;
    }

    /// Keeps visiting, several times a second, until told to stop.
    pub fn keep_visiting(&self) -> Visits {
        let visitor = self.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let answers = tokio::spawn(async move {
            let mut answers = Vec::new();
            while !stopped.load(Ordering::SeqCst) {
                answers.push(visitor.visit().await);
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            answers
        });
        Visits { stop, answers }
    }
}

pub struct Visits {
    stop: Arc<AtomicBool>,
    answers: JoinHandle<Vec<Result<String, String>>>,
}

impl Visits {
    pub async fn stop(self) -> Vec<Result<String, String>> {
        self.stop.store(true, Ordering::SeqCst);
        self.answers.await.unwrap()
    }

    /// Stops, and checks that every visit was answered, and with this.
    pub async fn were_all(self, answer: &str) {
        let answers = self.stop().await;
        assert!(answers.len() > 20, "only {} visits", answers.len());
        let wrong: Vec<_> = answers
            .iter()
            .filter(|visit| visit.as_deref() != Ok(answer))
            .take(5)
            .collect();
        assert!(wrong.is_empty(), "of {} visits: {wrong:?}", answers.len());
    }
}
