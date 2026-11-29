//! The Kubernetes Job that runs one build.
//!
//! A build executes the customer's own code — npm postinstall, composer scripts,
//! whatever a build script does — so the Job is written as a sandbox first and a build
//! second: no Kubernetes API token, no inbound traffic, a hard deadline, bounded
//! resources, and no retry.
//!
//! Pure functions, so what the sandbox actually permits is asserted in unit tests
//! rather than inferred from a cluster that happens to be configured correctly today.

use crate::github::GitAuth;
use chrono::{DateTime, Utc};
use k8s_openapi::api::batch::v1::{Job, JobSpec};
use k8s_openapi::api::core::v1::{
    Capabilities, Container, EmptyDirVolumeSource, EnvVar, PodSecurityContext, PodSpec,
    PodTemplateSpec, SeccompProfile, SecurityContext, Volume, VolumeMount,
};
use k8s_openapi::apimachinery::pkg::api::resource::Quantity;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use std::collections::BTreeMap;
use uuid::Uuid;

/// The namespace every build runs in.
pub const NAMESPACE: &str = "ryokai-builds";

/// The service account with no role bindings at all.
const SERVICE_ACCOUNT: &str = "builder";

/// The lifecycle API this platform speaks. Pinned, because the lifecycle refuses to
/// start without it and a silent upgrade would change build behaviour.
const PLATFORM_API: &str = "0.14";

/// The user the build runs as: the builder image's own `USER` (its `CNB_USER_ID` and
/// `CNB_GROUP_ID`).
///
/// It has to match exactly. The pod is not root, so if these differ from the builder's
/// the lifecycle tries to switch user and fails with "failed to exec as user
/// 1001:1001: operation not permitted" before a single buildpack runs. Paketo's Jammy
/// builders are 1001:1000 and its Noble builders 1001:1001. The lifecycle writes to
/// /layers and /cache as this user, so the volumes are made writable by its group
/// through fsGroup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuilderUser {
    pub uid: i64,
    pub gid: i64,
}

/// How long a build may run before the cluster stops it.
///
/// A hard ceiling rather than a nudge: a build that hangs holds a slot in a quota that
/// other customers' builds are queuing behind.
pub const DEADLINE_SECONDS: i64 = ryokai_shared::BUILD_DEADLINE_SECONDS;

/// How long a finished Job sticks around.
///
/// Long enough to read the logs from, short enough that finished Jobs do not
/// accumulate. The log is already copied into Postgres, so this is a convenience.
const TTL_AFTER_FINISHED_SECONDS: i32 = 1800;

#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub deployment_id: Uuid,
    pub workspace_id: Uuid,

    /// Clone URL, without credentials.
    pub clone_url: String,

    /// For a private repository: a short-lived, read-only token for this one
    /// repository, given to git as a header so it is never written into the
    /// checkout that the build reads.
    pub auth: Option<GitAuth>,

    /// The full hash of the commit detection read. A commit rather than a branch: the
    /// branch can move before this Job clones, and the build would then run settings
    /// chosen for one commit against the source of another.
    pub commit: String,

    /// Subdirectory to build, or empty for the repository root.
    pub root_directory: String,

    /// Where the result is pushed, tagged uniquely for this deployment.
    pub image_ref: String,

    /// Reused across builds of the same project, keyed on the lockfile hash.
    pub cache_image_ref: String,

    pub builder_image: String,
    pub builder_user: BuilderUser,

    /// Registries the lifecycle may talk to over plain HTTP. Empty in production.
    pub insecure_registries: Vec<String>,

    /// `BP_*` variables from detection.
    pub build_env: BTreeMap<String, String>,

    /// A static site, prepared before the buildpacks run; the buildpacks then get
    /// only the folder to serve and Ryokai's nginx configuration. See
    /// [`crate::detect::Site`].
    pub site: Option<SiteStep>,
}

/// How a static site is prepared: built with Bun or taken as committed, then the
/// folder to serve copied out alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteStep {
    /// Bun's image, used when `build` is set.
    pub bun_image: String,
    pub build: bool,
    pub folder: String,
}

#[must_use]
pub fn job_name(deployment_id: Uuid) -> String {
    // The full uuid: a Job name may be 63 characters and "build-" plus 36 fits, so
    // there is no reason to truncate and risk two builds colliding.
    format!("build-{deployment_id}")
}

fn revision_argument(commit: &str) -> String {
    format!("--revision={commit}")
}

fn init_container<'a>(job: &'a Job, name: &str) -> Option<&'a Container> {
    job.spec
        .as_ref()?
        .template
        .spec
        .as_ref()?
        .init_containers
        .as_ref()?
        .iter()
        .find(|container| container.name == name)
}

/// Whether a Job builds exactly this commit, read from what it was told to clone.
#[must_use]
pub fn builds_commit(job: &Job, commit: &str) -> bool {
    let wanted = revision_argument(commit);
    !commit.is_empty()
        && init_container(job, "fetch")
            .and_then(|fetch| fetch.args.as_ref())
            .is_some_and(|args| args.contains(&wanted))
}

/// Whether a Job has the step that prepares a static site.
#[must_use]
pub fn prepares_site(job: &Job) -> bool {
    init_container(job, "prepare").is_some()
}

/// When a Job ended, or `None` while it has not.
///
/// From the Job's terminal condition rather than its pod counts: the condition is the
/// cluster's own statement that nothing is running, and carries the time it happened.
#[must_use]
pub fn ended_at(job: &Job) -> Option<DateTime<Utc>> {
    let status = job.status.as_ref()?;
    let terminal = status.conditions.iter().flatten().find(|condition| {
        matches!(condition.type_.as_str(), "Complete" | "Failed") && condition.status == "True"
    })?;

    // Only a Job that succeeded has a completion time.
    status
        .completion_time
        .as_ref()
        .or(terminal.last_transition_time.as_ref())
        .map(|time| time.0)
}

#[must_use]
pub fn labels(request: &BuildRequest) -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "app.kubernetes.io/managed-by".to_owned(),
            "ryokai-forge".to_owned(),
        ),
        (
            "ryokai.dev/workspace".to_owned(),
            request.workspace_id.to_string(),
        ),
        (
            "ryokai.dev/deployment".to_owned(),
            request.deployment_id.to_string(),
        ),
    ])
}

#[must_use]
pub fn build_job(request: &BuildRequest) -> Job {
    let source_dir = if request.root_directory.is_empty() {
        "/workspace".to_owned()
    } else {
        format!("/workspace/{}", request.root_directory.trim_matches('/'))
    };
    // Built with Bun, the buildpacks are given only the output, copied to /site; the
    // source, its package.json and node_modules never reach them.
    let app_dir = if request.site.is_some() {
        "/site".to_owned()
    } else {
        source_dir.clone()
    };
    let mut init_containers = vec![fetch_container(request), configure_container(request)];
    if let Some(site) = &request.site {
        init_containers.push(prepare_container(site, &source_dir));
    }

    Job {
        metadata: ObjectMeta {
            name: Some(job_name(request.deployment_id)),
            namespace: Some(NAMESPACE.to_owned()),
            labels: Some(labels(request)),
            ..ObjectMeta::default()
        },
        spec: Some(JobSpec {
            // No retries. A failed build is a fact about the code, and running it
            // again produces the same failure, twice the log, and twice the bill.
            backoff_limit: Some(0),
            active_deadline_seconds: Some(DEADLINE_SECONDS),
            ttl_seconds_after_finished: Some(TTL_AFTER_FINISHED_SECONDS),
            template: PodTemplateSpec {
                metadata: Some(ObjectMeta {
                    labels: Some(labels(request)),
                    ..ObjectMeta::default()
                }),
                spec: Some(PodSpec {
                    restart_policy: Some("Never".to_owned()),
                    service_account_name: Some(SERVICE_ACCOUNT.to_owned()),
                    automount_service_account_token: Some(false),

                    // Builds run on the tenant pool, never beside the API server and
                    // the platform's database.
                    node_selector: Some(BTreeMap::from([(
                        "ryokai.dev/pool".to_owned(),
                        "tenant".to_owned(),
                    )])),

                    security_context: Some(PodSecurityContext {
                        run_as_non_root: Some(true),
                        run_as_user: Some(request.builder_user.uid),
                        run_as_group: Some(request.builder_user.gid),
                        // Without this the emptyDir volumes are owned by root and the
                        // lifecycle — which is not root — cannot write a single layer.
                        fs_group: Some(request.builder_user.gid),
                        seccomp_profile: Some(SeccompProfile {
                            type_: "RuntimeDefault".to_owned(),
                            localhost_profile: None,
                        }),
                        ..PodSecurityContext::default()
                    }),

                    init_containers: Some(init_containers),
                    containers: vec![creator_container(request, &app_dir)],
                    volumes: Some(vec![
                        scratch("workspace"),
                        scratch("layers"),
                        scratch("cache"),
                        scratch("platform"),
                        scratch("site"),
                    ]),
                    ..PodSpec::default()
                }),
            },
            ..JobSpec::default()
        }),
        ..Job::default()
    }
}

/// Shallow-clones the commit that was inspected into the shared volume.
///
/// `--revision` needs git 2.49 or newer, which the image's tag pins.
///
/// Separate from the build so a clone failure is distinguishable from a build failure:
/// "we could not reach your repository" and "your code did not compile" are different
/// problems with different fixes, and a developer should not have to read a log to
/// tell which they have.
fn fetch_container(request: &BuildRequest) -> Container {
    Container {
        name: "fetch".to_owned(),
        image: Some("alpine/git:2.49.1".to_owned()),
        // Arguments rather than a shell string: the header setting carries an
        // installation token, and a token interpolated into shell text can reach a log.
        command: Some(vec!["git".to_owned()]),
        args: Some(
            request
                .auth
                .iter()
                .flat_map(GitAuth::git_args)
                .chain([
                    "clone".to_owned(),
                    "--depth".to_owned(),
                    "1".to_owned(),
                    revision_argument(&request.commit),
                    request.clone_url.clone(),
                    "/workspace".to_owned(),
                ])
                .collect(),
        ),
        volume_mounts: Some(vec![mount("workspace", "/workspace")]),
        security_context: Some(hardened()),
        resources: Some(resources("250m", "256Mi", "500m", "512Mi")),
        ..Container::default()
    }
}

/// Writes detection's `BP_*` variables into the platform directory.
///
/// This step exists because setting them as container environment variables does not
/// work, which costs a confusing build to discover: the lifecycle reads its own
/// configuration from the process environment, but buildpacks read theirs from
/// `/platform/env/<NAME>` files. A static site built with `BP_WEB_SERVER` set only as
/// an env var gets as far as `nginx provides unused nginx` and then
/// `No buildpack groups passed detection` — which reads like the buildpack is missing
/// rather than like its configuration never arrived.
///
/// The values are written from the container's own environment rather than
/// interpolated into the script, so nothing ends up on a command line.
fn configure_container(request: &BuildRequest) -> Container {
    let env: Vec<EnvVar> = request
        .build_env
        .iter()
        .map(|(key, value)| EnvVar {
            name: key.clone(),
            value: Some(value.clone()),
            ..EnvVar::default()
        })
        .collect();

    Container {
        name: "configure".to_owned(),
        image: Some("busybox:1.37".to_owned()),
        command: Some(vec!["sh".to_owned(), "-c".to_owned()]),
        args: Some(vec![
            // No eval, and no values in the script text: the loop reads names and
            // values out of the environment it was given.
            r#"set -e
mkdir -p /platform/env
env | while IFS='=' read -r name value; do
  case "$name" in
    BP_*) printf '%s' "$value" > "/platform/env/$name" ;;
  esac
done
echo "wrote $(ls /platform/env | wc -l) build variables""#
                .to_owned(),
        ]),
        env: Some(env),
        volume_mounts: Some(vec![mount("platform", "/platform")]),
        security_context: Some(hardened()),
        resources: Some(resources("50m", "32Mi", "100m", "64Mi")),
        ..Container::default()
    }
}

/// nginx's configuration for every static site Ryokai serves.
///
/// Paketo's own (generated from `BP_WEB_SERVER`) has no caching rules at all, and the
/// image gives every file the same fixed 1980 timestamp so builds are reproducible.
/// Browsers read a page last modified in 1980 with no `Cache-Control` as one that
/// never changes and keep it for a very long time, and nginx builds its ETag from
/// that timestamp and the file's size, so two deploys of an equally long page carry
/// the same tag. A deploy could stay invisible until someone cleared their cache.
///
/// So: HTML and anything without a build hash is revalidated on every load, with the
/// timestamp and ETag checks off so the answer is always the current file; files a
/// build named with a content hash (`/assets/index-BnHBKR5C.js`,
/// `/static/js/main.3f2a91bc.js`) are cached for a year, because a new build gives
/// them new names. The rest follows Paketo's generated file: gzip, the single-page
/// fallback to `/`, and no dotfiles. `{{port}}` and `{{ tempDir }}` are filled in by
/// the nginx buildpack when the site starts.
pub const NGINX_CONF: &str = r#"worker_processes 1;
daemon off;
error_log stderr;

events {
  worker_connections 1024;
}

http {
  client_body_temp_path {{ tempDir }}/client_body_temp;
  proxy_temp_path {{ tempDir }}/proxy_temp;
  fastcgi_temp_path {{ tempDir }}/fastcgi_temp;

  charset utf-8;
  # Listed here because the site directory has no mime.types to include.
  types {
    text/html html htm shtml;
    text/css css;
    text/xml xml;
    image/gif gif;
    image/jpeg jpeg jpg;
    application/javascript js;
    application/atom+xml atom;
    application/rss+xml rss;
    font/ttf ttf;
    font/woff woff;
    font/woff2 woff2;
    text/mathml mml;
    text/plain txt;
    text/vnd.sun.j2me.app-descriptor jad;
    text/vnd.wap.wml wml;
    text/x-component htc;
    text/cache-manifest manifest;
    image/png png;
    image/tiff tif tiff;
    image/vnd.wap.wbmp wbmp;
    image/x-icon ico;
    image/x-jng jng;
    image/x-ms-bmp bmp;
    image/svg+xml svg svgz;
    image/webp webp;
    image/avif avif;
    application/java-archive jar war ear;
    application/mac-binhex40 hqx;
    application/msword doc;
    application/pdf pdf;
    application/postscript ps eps ai;
    application/rtf rtf;
    application/vnd.ms-excel xls;
    application/vnd.ms-powerpoint ppt;
    application/vnd.wap.wmlc wmlc;
    application/vnd.google-earth.kml+xml  kml;
    application/vnd.google-earth.kmz kmz;
    application/x-7z-compressed 7z;
    application/x-cocoa cco;
    application/x-java-archive-diff jardiff;
    application/x-java-jnlp-file jnlp;
    application/x-makeself run;
    application/x-perl pl pm;
    application/x-pilot prc pdb;
    application/x-rar-compressed rar;
    application/x-redhat-package-manager  rpm;
    application/x-sea sea;
    application/x-shockwave-flash swf;
    application/x-stuffit sit;
    application/x-tcl tcl tk;
    application/x-x509-ca-cert der pem crt;
    application/x-xpinstall xpi;
    application/xhtml+xml xhtml;
    application/zip zip;
    application/octet-stream bin exe dll;
    application/octet-stream deb;
    application/octet-stream dmg;
    application/octet-stream eot;
    application/octet-stream iso img;
    application/octet-stream msi msp msm;
    application/json json;
    application/manifest+json webmanifest;
    application/wasm wasm;
    text/javascript mjs;
    audio/midi mid midi kar;
    audio/mpeg mp3;
    audio/ogg ogg;
    audio/x-m4a m4a;
    audio/x-realaudio ra;
    video/3gpp 3gpp 3gp;
    video/mp4 mp4;
    video/mpeg mpeg mpg;
    video/quicktime mov;
    video/webm webm;
    video/x-flv flv;
    video/x-m4v m4v;
    video/x-mng mng;
    video/x-ms-asf asx asf;
    video/x-ms-wmv wmv;
    video/x-msvideo avi;
  }
  default_type application/octet-stream;
  access_log /dev/stdout;

  sendfile on;
  tcp_nopush on;
  keepalive_timeout 30;
  port_in_redirect off;
  server_tokens off;

  gzip on;
  gzip_static always;
  gzip_proxied any;
  gzip_min_length 1100;
  gzip_comp_level 6;
  gzip_vary on;
  gzip_types text/plain text/css text/xml text/javascript application/javascript application/json application/xml image/svg+xml font/ttf font/otf;

  server {
    listen {{port}} default_server;
    server_name _;
    root /site;
    index index.html index.htm;

    # Named by a build with a content hash: a new build means a new name.
    # Quoted: nginx reads an unquoted `{` as the start of a block.
    location ~* "^/(assets|static)/.+[.-][A-Za-z0-9_-]{8,}\.[A-Za-z0-9]+$" {
      add_header Cache-Control "public, max-age=31536000, immutable" always;
      try_files $uri =404;
    }

    location / {
      add_header Cache-Control "no-cache" always;
      etag off;
      if_modified_since off;
      try_files $uri $uri/ /index.html;
    }

    location ~ /\.(?!well-known) {
      deny all;
      return 404;
    }
  }
}
"#;

/// Prepares a static site in /site: builds it with Bun if it has a build, then copies
/// the folder to serve there with Ryokai's nginx configuration.
///
/// The commands are fixed text; folder names and the configuration arrive as
/// environment variables, so nothing from a repository is interpolated into the
/// script. It can run the customer's build script, so it gets the same sandbox as the
/// buildpack step: not root, no service-account token, all capabilities dropped.
fn prepare_container(site: &SiteStep, source_dir: &str) -> Container {
    let env = [
        ("APP_DIR", source_dir),
        ("FOLDER", site.folder.as_str()),
        ("NGINX_CONF", NGINX_CONF),
        // Bun writes its install cache and global state under $HOME; the image's home
        // is root's, and this runs as the builder's user.
        ("HOME", "/tmp"),
        ("BUN_INSTALL_CACHE_DIR", "/cache/bun"),
        ("CI", "true"),
        ("NO_COLOR", "1"),
    ]
    .into_iter()
    .map(|(name, value)| EnvVar {
        name: name.to_owned(),
        value: Some(value.to_owned()),
        ..EnvVar::default()
    })
    .collect();

    let build = if site.build {
        r#"echo "Installing dependencies with Bun $(bun --version)"
bun install
echo "Building with bun run build"
bun run build
"#
    } else {
        ""
    };
    let script = format!(
        r#"set -e
cd "$APP_DIR"
{build}if [ ! -d "$FOLDER" ]; then
  echo "There is no $FOLDER folder to serve. Set the output folder in your build tool, or tell us where it is."
  exit 1
fi
cp -R "$FOLDER"/. /site/
printf '%s' "$NGINX_CONF" > /site/nginx.conf
echo "Serving $FOLDER""#
    );

    Container {
        name: "prepare".to_owned(),
        // Debian-based, so it has the shell this runs in; a site with no build needs
        // nothing more than a shell and cp.
        image: Some(if site.build {
            site.bun_image.clone()
        } else {
            "busybox:1.37".to_owned()
        }),
        command: Some(vec!["sh".to_owned(), "-c".to_owned()]),
        args: Some(vec![script]),
        env: Some(env),
        volume_mounts: Some(vec![
            mount("workspace", "/workspace"),
            mount("cache", "/cache"),
            mount("site", "/site"),
        ]),
        security_context: Some(hardened()),
        resources: Some(resources("500m", "1Gi", "2", "3Gi")),
        ..Container::default()
    }
}

/// Runs the Cloud Native Buildpacks lifecycle, which detects, builds and pushes in one
/// pass without a Docker daemon anywhere.
fn creator_container(request: &BuildRequest, app_dir: &str) -> Container {
    let mut args = vec![
        format!("-app={app_dir}"),
        "-layers=/layers".to_owned(),
        "-platform=/platform".to_owned(),
        "-cache-dir=/cache".to_owned(),
        format!("-cache-image={}", request.cache_image_ref),
        "-log-level=info".to_owned(),
        // Colour codes in a log that is stored and replayed in a browser are noise.
        "-no-color".to_owned(),
    ];

    for registry in &request.insecure_registries {
        args.push(format!("-insecure-registry={registry}"));
    }

    // The image reference is positional and must come last.
    args.push(request.image_ref.clone());

    // Only the lifecycle's own configuration. Buildpack configuration goes through
    // /platform/env, written by the configure step above.
    let env = vec![EnvVar {
        name: "CNB_PLATFORM_API".to_owned(),
        value: Some(PLATFORM_API.to_owned()),
        ..EnvVar::default()
    }];

    Container {
        name: "build".to_owned(),
        image: Some(request.builder_image.clone()),
        command: Some(vec!["/cnb/lifecycle/creator".to_owned()]),
        args: Some(args),
        env: Some(env),
        volume_mounts: Some(vec![
            mount("workspace", "/workspace"),
            mount("layers", "/layers"),
            mount("cache", "/cache"),
            mount("platform", "/platform"),
            mount("site", "/site"),
        ]),
        security_context: Some(hardened()),
        resources: Some(resources("500m", "1Gi", "2", "3Gi")),
        ..Container::default()
    }
}

/// The security context both containers run with.
fn hardened() -> SecurityContext {
    SecurityContext {
        allow_privilege_escalation: Some(false),
        privileged: Some(false),
        capabilities: Some(Capabilities {
            drop: Some(vec!["ALL".to_owned()]),
            add: None,
        }),
        // Not read-only: a build writes, constantly. The writes land in emptyDir
        // volumes that live and die with the pod.
        read_only_root_filesystem: Some(false),
        ..SecurityContext::default()
    }
}

fn resources(
    cpu_request: &str,
    memory_request: &str,
    cpu_limit: &str,
    memory_limit: &str,
) -> k8s_openapi::api::core::v1::ResourceRequirements {
    k8s_openapi::api::core::v1::ResourceRequirements {
        requests: Some(BTreeMap::from([
            ("cpu".to_owned(), Quantity(cpu_request.to_owned())),
            ("memory".to_owned(), Quantity(memory_request.to_owned())),
        ])),
        limits: Some(BTreeMap::from([
            ("cpu".to_owned(), Quantity(cpu_limit.to_owned())),
            ("memory".to_owned(), Quantity(memory_limit.to_owned())),
        ])),
        claims: None,
    }
}

/// Scratch space that lives and dies with the build.
///
/// emptyDir rather than a volume claim: nothing here outlives the build. What does
/// need to survive — the layer cache — is pushed to the registry as an image, so it is
/// shared between builds on different nodes rather than pinned to one.
fn scratch(name: &str) -> Volume {
    Volume {
        name: name.to_owned(),
        empty_dir: Some(EmptyDirVolumeSource::default()),
        ..Volume::default()
    }
}

fn mount(name: &str, path: &str) -> VolumeMount {
    VolumeMount {
        name: name.to_owned(),
        mount_path: path.to_owned(),
        ..VolumeMount::default()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn request() -> BuildRequest {
        BuildRequest {
            deployment_id: Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap(),
            workspace_id: Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap(),
            clone_url: "https://github.com/ama/checkout.git".to_owned(),
            auth: Some(GitAuth::installation_token("ghs_secret")),
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            root_directory: String::new(),
            image_ref: "registry:5000/ama/checkout:abc123".to_owned(),
            cache_image_ref: "registry:5000/ama/checkout:cache-9f8e".to_owned(),
            builder_image: "registry:5000/paketo/builder:noble".to_owned(),
            builder_user: BuilderUser {
                uid: 1001,
                gid: 1001,
            },
            site: None,
            insecure_registries: vec!["registry:5000".to_owned()],
            build_env: BTreeMap::from([
                ("BP_NODE_RUN_SCRIPTS".to_owned(), "build".to_owned()),
                ("BP_WEB_SERVER".to_owned(), "nginx".to_owned()),
            ]),
        }
    }

    fn pod(request: &BuildRequest) -> PodSpec {
        build_job(request).spec.unwrap().template.spec.unwrap()
    }

    #[test]
    fn a_failed_build_is_not_retried() {
        let spec = build_job(&request()).spec.unwrap();

        // Running it again produces the same failure, twice the log and twice the
        // bill. Whether to retry is the developer's call.
        assert_eq!(spec.backoff_limit, Some(0));
    }

    #[test]
    fn a_build_has_a_hard_deadline() {
        let spec = build_job(&request()).spec.unwrap();

        // A hung build holds a slot in a quota other customers' builds queue behind.
        assert_eq!(spec.active_deadline_seconds, Some(DEADLINE_SECONDS));
        assert!(spec.ttl_seconds_after_finished.is_some());
    }

    #[test]
    fn a_build_gets_no_kubernetes_api_token() {
        let spec = pod(&request());

        assert_eq!(spec.automount_service_account_token, Some(false));
        assert_eq!(spec.service_account_name.as_deref(), Some(SERVICE_ACCOUNT));
    }

    #[test]
    fn builds_run_on_the_tenant_pool() {
        let spec = pod(&request());

        // Never beside the API server and the platform's own database.
        assert_eq!(
            spec.node_selector.unwrap().get("ryokai.dev/pool"),
            Some(&"tenant".to_owned())
        );
    }

    fn bun_request() -> BuildRequest {
        BuildRequest {
            root_directory: "apps/web".to_owned(),
            site: Some(SiteStep {
                bun_image: "oven/bun:1".to_owned(),
                build: true,
                folder: "dist".to_owned(),
            }),
            ..request()
        }
    }

    #[test]
    fn a_bun_build_runs_bun_first_and_gives_the_buildpacks_only_its_output() {
        let spec = pod(&bun_request());
        let steps: Vec<String> = spec
            .init_containers
            .as_ref()
            .unwrap()
            .iter()
            .map(|container| container.name.clone())
            .collect();
        assert_eq!(steps, ["fetch", "configure", "prepare"]);

        let prepare = &spec.init_containers.as_ref().unwrap()[2];
        assert_eq!(prepare.image.as_deref(), Some("oven/bun:1"));
        let script = &prepare.args.as_ref().unwrap()[0];
        assert!(script.contains("bun install") && script.contains("bun run build"));
        // Folder names arrive as variables, never in the script text.
        assert!(!script.contains("apps/web") && !script.contains("dist"));
        let env: BTreeMap<_, _> = prepare
            .env
            .clone()
            .unwrap()
            .into_iter()
            .map(|var| (var.name, var.value.unwrap_or_default()))
            .collect();
        assert_eq!(env["APP_DIR"], "/workspace/apps/web");
        assert_eq!(env["FOLDER"], "dist");
        assert_eq!(env["NGINX_CONF"], NGINX_CONF);
        assert!(script.contains("> /site/nginx.conf"));
        assert_eq!(
            prepare
                .security_context
                .as_ref()
                .unwrap()
                .allow_privilege_escalation,
            Some(false)
        );

        // The buildpacks build /site, where only the output was copied.
        let args = spec.containers[0].args.clone().unwrap();
        assert!(args.contains(&"-app=/site".to_owned()), "{args:?}");
    }

    #[test]
    fn without_bun_there_is_no_prepare_step_and_the_source_is_built() {
        let spec = pod(&request());
        assert_eq!(spec.init_containers.as_ref().unwrap().len(), 2);
        let args = spec.containers[0].args.clone().unwrap();
        assert!(args.contains(&"-app=/workspace".to_owned()), "{args:?}");
    }

    #[test]
    fn the_pod_runs_as_the_lifecycle_user_with_a_writable_group() {
        let security = pod(&request()).security_context.unwrap();

        assert_eq!(security.run_as_non_root, Some(true));
        assert_eq!(security.run_as_user, Some(1001));
        assert_eq!(security.run_as_group, Some(1001));
        // Without fsGroup the emptyDir volumes are owned by root and the lifecycle —
        // which is not root — cannot write a single layer.
        assert_eq!(security.fs_group, Some(1001));
    }

    #[test]
    fn every_container_drops_all_capabilities() {
        let spec = pod(&request());
        let containers: Vec<&Container> = spec
            .init_containers
            .as_ref()
            .unwrap()
            .iter()
            .chain(spec.containers.iter())
            .collect();

        assert_eq!(containers.len(), 3);
        for container in containers {
            let security = container.security_context.clone().unwrap();
            assert_eq!(security.allow_privilege_escalation, Some(false));
            assert_eq!(
                security.capabilities.unwrap().drop,
                Some(vec!["ALL".to_owned()])
            );
        }
    }

    #[test]
    fn the_clone_url_is_an_argument_rather_than_shell_text() {
        let spec = pod(&request());
        let fetch = &spec.init_containers.as_ref().unwrap()[0];

        // The token travels as a header setting given straight to git: not shell
        // text, and not in the URL, which git would save into the checkout's
        // `.git/config` where the build could read it.
        assert_eq!(fetch.command.clone().unwrap(), vec!["git".to_owned()]);
        let args = fetch.args.clone().unwrap();
        assert_eq!(args[..2], request().auth.unwrap().git_args());
        assert_eq!(args[2], "clone");
        assert!(args.contains(&request().clone_url));
        assert!(
            args.iter().all(|arg| !arg.contains("ghs_secret")),
            "only base64 in the header"
        );
        assert!(
            !fetch
                .command
                .clone()
                .unwrap()
                .iter()
                .any(|part| part.contains("sh"))
        );
    }

    #[test]
    fn a_job_is_matched_by_the_commit_it_clones() {
        let job = build_job(&request());
        assert!(builds_commit(&job, &request().commit));
        assert!(!builds_commit(&job, &"f".repeat(40)));
        assert!(!builds_commit(&job, ""));
        assert!(!builds_commit(&Job::default(), &request().commit));
    }

    #[test]
    fn a_job_says_whether_it_prepares_a_site() {
        assert!(!prepares_site(&build_job(&request())));
        assert!(prepares_site(&build_job(&bun_request())));
    }

    fn job_with(status: serde_json::Value) -> Job {
        serde_json::from_value(serde_json::json!({ "metadata": {}, "status": status })).unwrap()
    }

    #[test]
    fn a_running_job_has_not_ended() {
        assert_eq!(ended_at(&Job::default()), None);
        assert_eq!(
            ended_at(&job_with(serde_json::json!({ "active": 1 }))),
            None
        );
        // Failing, with its pod still being stopped.
        assert_eq!(
            ended_at(&job_with(serde_json::json!({
                "conditions": [{
                    "type": "FailureTarget", "status": "True",
                    "lastTransitionTime": "2026-11-29T10:00:00Z"
                }]
            }))),
            None
        );
    }

    #[test]
    fn a_finished_job_says_when_it_ended() {
        let succeeded = job_with(serde_json::json!({
            "completionTime": "2026-11-29T10:05:00Z",
            "conditions": [{
                "type": "Complete", "status": "True",
                "lastTransitionTime": "2026-11-29T10:05:01Z"
            }]
        }));
        assert_eq!(
            ended_at(&succeeded).unwrap().to_rfc3339(),
            "2026-11-29T10:05:00+00:00"
        );

        let failed = job_with(serde_json::json!({
            "conditions": [{
                "type": "Failed", "status": "True", "reason": "DeadlineExceeded",
                "lastTransitionTime": "2026-11-29T10:30:00Z"
            }]
        }));
        assert_eq!(
            ended_at(&failed).unwrap().to_rfc3339(),
            "2026-11-29T10:30:00+00:00"
        );
    }

    #[test]
    fn cloning_is_shallow_and_pinned_to_the_inspected_commit() {
        let spec = pod(&request());
        let args = spec.init_containers.as_ref().unwrap()[0]
            .args
            .clone()
            .unwrap();

        // A build needs one commit. Fetching the history of a large repository is
        // minutes of someone else's time and bandwidth.
        assert!(args.contains(&"--depth".to_owned()));
        // Never by branch, which may have moved since detection read it.
        assert!(args.contains(&format!("--revision={}", request().commit)));
        assert!(!args.iter().any(|arg| arg.starts_with("--branch")));
    }

    #[test]
    fn fetching_is_a_separate_step_from_building() {
        let spec = pod(&request());

        // "We could not reach your repository" and "your code did not compile" are
        // different problems, and a developer should not read a log to tell which.
        assert_eq!(spec.init_containers.as_ref().unwrap()[0].name, "fetch");
        assert_eq!(spec.containers[0].name, "build");
    }

    #[test]
    fn the_app_directory_follows_the_root_directory() {
        let at_root = pod(&request());
        assert!(
            at_root.containers[0]
                .args
                .clone()
                .unwrap()
                .contains(&"-app=/workspace".to_owned())
        );

        let mut nested = request();
        nested.root_directory = "apps/web".to_owned();
        assert!(
            pod(&nested).containers[0]
                .args
                .clone()
                .unwrap()
                .contains(&"-app=/workspace/apps/web".to_owned())
        );
    }

    #[test]
    fn a_root_directory_with_stray_slashes_still_resolves() {
        let mut messy = request();
        messy.root_directory = "/apps/web/".to_owned();

        assert!(
            pod(&messy).containers[0]
                .args
                .clone()
                .unwrap()
                .contains(&"-app=/workspace/apps/web".to_owned())
        );
    }

    #[test]
    fn the_image_reference_is_the_last_argument() {
        let args = pod(&request()).containers[0].args.clone().unwrap();

        // The lifecycle takes it positionally, so anything appended after it is read
        // as the image name instead.
        assert_eq!(args.last(), Some(&request().image_ref));
    }

    #[test]
    fn insecure_registries_are_passed_through() {
        let args = pod(&request()).containers[0].args.clone().unwrap();
        assert!(args.contains(&"-insecure-registry=registry:5000".to_owned()));

        let mut secure = request();
        secure.insecure_registries.clear();
        let secure_args = pod(&secure).containers[0].args.clone().unwrap();
        assert!(
            !secure_args
                .iter()
                .any(|arg| arg.starts_with("-insecure-registry"))
        );
    }

    #[test]
    fn the_layer_cache_is_an_image_rather_than_a_volume() {
        let args = pod(&request()).containers[0].args.clone().unwrap();

        // Pushed to the registry, so it is shared between builds on different nodes
        // rather than pinned to whichever one built last.
        assert!(args.contains(&format!("-cache-image={}", request().cache_image_ref)));
    }

    #[test]
    fn the_platform_api_is_pinned() {
        let env = pod(&request()).containers[0].env.clone().unwrap();
        let api = env.iter().find(|v| v.name == "CNB_PLATFORM_API").unwrap();

        // The lifecycle refuses to start without it, and letting it drift would change
        // build behaviour without a commit saying so.
        assert_eq!(api.value.as_deref(), Some(PLATFORM_API));
    }

    // The finding that cost a confusing build: buildpacks read their configuration
    // from /platform/env files, not from the container's environment. Set only as env
    // vars, a static site fails with "nginx provides unused nginx" and then "No
    // buildpack groups passed detection", which reads like a missing buildpack.
    #[test]
    fn detection_env_is_written_to_the_platform_directory() {
        let spec = pod(&request());
        let configure = &spec.init_containers.as_ref().unwrap()[1];

        assert_eq!(configure.name, "configure");
        let names: Vec<String> = configure
            .env
            .clone()
            .unwrap()
            .iter()
            .map(|v| v.name.clone())
            .collect();
        assert!(names.contains(&"BP_NODE_RUN_SCRIPTS".to_owned()));
        assert!(names.contains(&"BP_WEB_SERVER".to_owned()));

        let script = configure.args.clone().unwrap().join(" ");
        assert!(script.contains("/platform/env"));
        // Values come out of the environment rather than being interpolated into the
        // script, so nothing reaches a command line.
        assert!(
            !script.contains("nginx"),
            "a value was baked into the script"
        );
        assert!(!script.contains("eval"));
    }

    #[test]
    fn the_build_container_carries_only_lifecycle_configuration() {
        let env = pod(&request()).containers[0].env.clone().unwrap();
        let names: Vec<String> = env.iter().map(|v| v.name.clone()).collect();

        assert_eq!(names, vec!["CNB_PLATFORM_API".to_owned()]);
    }

    #[test]
    fn the_same_detection_produces_the_same_job() {
        // So a diff between two builds means something.
        assert_eq!(build_job(&request()), build_job(&request()));
    }

    #[test]
    fn scratch_space_does_not_outlive_the_build() {
        let volumes = pod(&request()).volumes.unwrap();

        // workspace, layers, cache, platform, and site (where a Bun build's output
        // is handed to the buildpacks).
        assert_eq!(volumes.len(), 5);
        for volume in volumes {
            assert!(
                volume.empty_dir.is_some(),
                "{} is not scratch space",
                volume.name
            );
            assert!(volume.persistent_volume_claim.is_none());
        }
    }

    #[test]
    fn the_job_name_identifies_the_deployment() {
        let name = job_name(request().deployment_id);

        assert_eq!(name, format!("build-{}", request().deployment_id));
        assert!(name.len() <= 63, "a Job name may be 63 characters");
    }

    #[test]
    fn the_job_is_labelled_for_its_deployment_and_workspace() {
        let labels = labels(&request());

        assert_eq!(
            labels.get("ryokai.dev/deployment"),
            Some(&request().deployment_id.to_string())
        );
        assert_eq!(
            labels.get("ryokai.dev/workspace"),
            Some(&request().workspace_id.to_string())
        );
    }
}
