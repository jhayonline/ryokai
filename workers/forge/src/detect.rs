//! Working out how a repository builds.
//!
//! The whole proposition is that a developer picks a repository and does not configure
//! anything, which makes this the most product-critical logic in the platform: a wrong
//! answer is not a crash, it is a build that succeeds and produces something the
//! developer did not ask for.
//!
//! So two rules shape it. The order is explicit and documented rather than
//! a pile of heuristics — a repository matching several signals resolves the same way
//! every time. And nothing here executes anything: detection reads file names and
//! parses two or three known files, and every line of customer code runs inside the
//! build Job instead.

use ryokai_shared::domain::{Builder, Framework};
use std::collections::{BTreeMap, BTreeSet};

/// What detection was given: a file listing, plus the contents of the few files worth
/// reading.
#[derive(Debug, Default, Clone)]
pub struct Repository {
    files: BTreeSet<String>,
    contents: BTreeMap<String, String>,
}

impl Repository {
    #[must_use]
    pub fn new(files: impl IntoIterator<Item = String>) -> Self {
        Self {
            files: files.into_iter().collect(),
            contents: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_file(mut self, path: &str, contents: &str) -> Self {
        self.files.insert(path.to_owned());
        self.contents.insert(path.to_owned(), contents.to_owned());
        self
    }

    fn has(&self, path: &str) -> bool {
        self.files.contains(path)
    }

    /// True when any file matches `<stem>.<ext>` for the extensions a JS config uses.
    fn has_config(&self, stem: &str) -> bool {
        ["js", "mjs", "cjs", "ts", "mts"]
            .iter()
            .any(|ext| self.has(&format!("{stem}.{ext}")))
    }

    fn read(&self, path: &str) -> Option<&str> {
        self.contents.get(path).map(String::as_str)
    }

    /// The version in `.python-version`, ignoring comments and blank lines.
    fn pinned_python(&self) -> Option<String> {
        let contents = self.read(".python-version")?;

        contents
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
    }

    /// Any path whose last two segments are `<something>/wsgi.py`.
    fn wsgi_module(&self) -> Option<String> {
        self.files.iter().find_map(|path| {
            let rest = path.strip_suffix("/wsgi.py")?;
            // Only a top-level Django project package, not something vendored deep in
            // a dependency directory.
            (!rest.contains('/')).then(|| rest.to_owned())
        })
    }
}

/// What to do with the repository, and what to tell the developer about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub framework: Framework,
    pub builder: Builder,

    /// Buildpack configuration. Paketo is driven by `BP_*` variables at build time,
    /// so this is how a framework's needs are expressed rather than a shell script.
    pub build_env: BTreeMap<String, String>,

    /// What the web process runs. None leaves the buildpack's own default, which is
    /// usually right and always better than a guess.
    pub start_command: Option<String>,

    /// The size this framework is given unless the customer changes it.
    ///
    /// Framework-aware because the floor differs by an order of magnitude: a static
    /// site needs enough memory for nginx, and a JVM needs enough not to die. Starting
    /// everything at the same size either wastes a customer's money or looks broken.
    pub size: &'static str,

    /// Readiness path. Empty means "probe the port instead of asking for a page",
    /// which is the only readiness signal that works for every framework — an app
    /// that answers 404 at `/` is running perfectly well.
    pub health_check_path: String,

    /// Shown with the detection result. These exist because a silent assumption is
    /// what makes a developer distrust the whole feature.
    pub notes: Vec<String>,

    /// Set when the build cannot succeed and we already know why.
    ///
    /// Failing in ten seconds with a sentence beats failing in two minutes with a
    /// stack trace from inside someone else's tool. The developer's next action is the
    /// same either way; only the time and the confusion differ.
    pub blocker: Option<String>,

    /// A static site, prepared before the buildpacks run; see [`Site`].
    pub site: Option<Site>,
}

/// A static site, prepared in a step of its own before the buildpacks see it.
///
/// That step builds it with Bun when it has a build (Paketo has no Bun support: its
/// Node.js buildpacks run npm or Yarn), or takes it as it is when it has none. Either
/// way it copies only the folder to serve, together with Ryokai's own nginx
/// configuration, to a clean directory, and the buildpacks are given just that. With
/// no package.json in what they are given they install no Node and no npm, and
/// nginx serves with Ryokai's caching rules rather than none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// Run `bun install` and `bun run build` first.
    pub build: bool,
    /// The folder to serve, relative to the app directory: the build's output, or
    /// `.` for a site served as committed.
    pub folder: String,
}

impl Detection {
    fn serving(mut self, site: Site) -> Self {
        self.site = Some(site);
        self
    }

    fn new(framework: Framework, builder: Builder) -> Self {
        Self {
            framework,
            builder,
            build_env: BTreeMap::new(),
            start_command: None,
            size: "nano",
            health_check_path: String::new(),
            notes: Vec::new(),
            blocker: None,
            site: None,
        }
    }

    const fn sized(mut self, size: &'static str) -> Self {
        self.size = size;
        self
    }

    fn probe(mut self, path: &str) -> Self {
        self.health_check_path = path.to_owned();
        self
    }

    fn blocked(mut self, reason: &str) -> Self {
        self.blocker = Some(reason.to_owned());
        self
    }

    fn env(mut self, key: &str, value: &str) -> Self {
        self.build_env.insert(key.to_owned(), value.to_owned());
        self
    }

    fn start(mut self, command: &str) -> Self {
        self.start_command = Some(command.to_owned());
        self
    }

    fn note(mut self, note: &str) -> Self {
        self.notes.push(note.to_owned());
        self
    }
}

/// Decides how a repository builds.
///
/// The order below is the contract. It is checked top to bottom and the first match
/// wins, so a Next.js app that also has a Dockerfile is built by its Dockerfile, and a
/// Laravel app that also has a package.json is still Laravel.
#[must_use]
pub fn detect(repo: &Repository) -> Detection {
    // A developer who wrote a Dockerfile has already decided how this builds, and
    // overriding them would be both wrong and infuriating.
    if repo.has("Dockerfile") {
        // Unknown contents, so the middle of the range rather than the floor.
        return Detection::new(Framework::Dockerfile, Builder::Dockerfile)
            .sized("micro")
            .note("Built from your Dockerfile. Buildpack detection was skipped.");
    }

    // The dependency as well as the config file: next.config.* is optional, and a
    // `create-next-app` project that never needed one would otherwise be detected as
    // plain Node — which builds, starts, and serves nothing useful.
    if repo.has_config("next.config") || depends_on(repo, "next") {
        return node_based(repo, Framework::Nextjs)
            .note("Next.js detected. `next build` runs at build time and `next start` serves it.");
    }

    if repo.has_config("nuxt.config") || depends_on(repo, "nuxt") {
        return node_based(repo, Framework::Nuxt).note("Nuxt detected.");
    }

    if repo.has("artisan") && repo.has("composer.json") {
        return laravel(repo);
    }

    if repo.has("manage.py") {
        return django(repo);
    }

    if repo.has("config/application.rb") {
        return rails(repo);
    }

    if repo.has("go.mod") {
        // A compiled binary with no runtime to load.
        return Detection::new(Framework::Go, Builder::Buildpack)
            .sized("nano")
            .note("Go detected. The compiled binary is the only thing in the final image.");
    }

    if repo.has("package.json") {
        // A package.json with no start script is a library, a toolchain, or the build
        // step for something static — not a server. Treated as static when there is
        // an index.html to serve, and reported as unknown otherwise rather than
        // producing an image that starts and immediately exits.
        if has_script(repo, "start") {
            return node_based(repo, Framework::Node)
                .note("Node.js detected from your `start` script.");
        }

        // A `build` script and no `start`: a frontend whose output is the site. The
        // output is never committed, so looking for an index.html in the repository
        // finds the source one (a Vite project's loads /src/main.tsx) and serves a
        // blank page. Build it, then serve what the build wrote.
        if has_script(repo, "build") {
            return built_site(repo);
        }

        if let Some(detection) = static_site(repo) {
            return detection.note(
                "No `start` script found, so this is being served as a static site. \
                 Add one if it should run a server.",
            );
        }

        return Detection::new(Framework::Unknown, Builder::Buildpack).note(
            "A package.json was found with no `start` script and nothing to serve. \
             Tell us how to build and start this.",
        );
    }

    if let Some(detection) = static_site(repo) {
        return detection;
    }

    Detection::new(Framework::Unknown, Builder::Buildpack)
        .note("Nothing recognisable was found. Add a Dockerfile, or tell us how to build this.")
}

/// The shared shape of every Node-based framework.
fn node_based(repo: &Repository, framework: Framework) -> Detection {
    // Node holds its whole dependency tree in memory at start-up; nano is where a
    // framework boot gets OOM-killed rather than slow.
    let mut detection = Detection::new(framework, Builder::Buildpack).sized("micro");

    // Buildpacks do not guess at npm scripts: a `build` script is only run when it is
    // named. Most frameworks need it, and not running it produces an image that boots
    // and serves nothing.
    if has_script(repo, "build") {
        detection = detection.env("BP_NODE_RUN_SCRIPTS", "build");
    }

    if let Some(procfile_web) = procfile_web(repo) {
        detection = detection
            .start(&procfile_web)
            .note("Your Procfile's `web:` entry is being used as the start command.");
    }

    detection
}

fn laravel(repo: &Repository) -> Detection {
    let mut detection = Detection::new(Framework::Laravel, Builder::Buildpack)
        .sized("micro")
        // Laravel serves from public/, and pointing a web server at the project root
        // exposes .env, composer.json and the whole application source.
        .env("BP_PHP_SERVER", "nginx")
        .env("BP_PHP_WEB_DIR", "public")
        .note("Laravel detected. nginx serves public/ in front of php-fpm.");

    if !repo.has("composer.lock") {
        // The PHP buildpack runs `composer check-platform-reqs --lock`, which needs a
        // lock file and throws a PHP stack trace without one. The Laravel skeleton
        // gitignores composer.lock, so this is the first thing a new Laravel project
        // hits — and two minutes of build time to reach an unreadable error is worse
        // than ten seconds to reach a sentence.
        detection = detection.blocked(
            "No composer.lock in the repository. PHP builds need one committed: run \
             `composer update` and commit composer.lock.",
        );
    }

    if repo.has("package.json") {
        // The PHP buildpack does not run npm, so Vite or Mix assets are not built.
        // Said plainly, because the failure is a working site with no styling, which
        // is the kind of thing a developer blames the platform for.
        detection = detection.note(
            "This project also has a package.json. PHP builds do not run npm, so \
             compiled assets must be committed or built by a Dockerfile.",
        );
    }

    detection
}

fn django(repo: &Repository) -> Detection {
    let mut detection =
        Detection::new(Framework::Django, Builder::Buildpack).note("Django detected.");

    // Before the Procfile branch below, which returns early: the pinned version
    // applies however the start command is decided.
    //
    // Passed through rather than left for the buildpack to find, so an unavailable
    // version fails with "3.15 is not available" instead of the buildpack quietly
    // choosing an older one — which then fails much later as four thousand characters
    // of pip output about a package version it could not match.
    if let Some(version) = repo.pinned_python() {
        detection = detection
            .env("BP_CPYTHON_VERSION", &version)
            .note(&format!("Your .python-version asks for Python {version}."));
    }

    if let Some(procfile_web) = procfile_web(repo) {
        return detection
            .start(&procfile_web)
            .note("Your Procfile's `web:` entry is being used as the start command.");
    }

    // Derived from where wsgi.py actually is, rather than assumed from the repository
    // name — the two differ often enough that guessing produces a start command that
    // fails on the first request.
    if let Some(module) = repo.wsgi_module() {
        detection = detection
            .start(&format!(
                "gunicorn {module}.wsgi:application --bind 0.0.0.0:$PORT"
            ))
            .note(&format!("Serving {module}.wsgi with gunicorn."));
    } else {
        detection = detection.note(
            "No wsgi.py was found next to manage.py, so we could not work out the \
             start command. Add a Procfile with a `web:` entry.",
        );
    }

    detection
}

fn rails(repo: &Repository) -> Detection {
    let detection = Detection::new(Framework::Rails, Builder::Buildpack)
        .sized("small")
        .note("Rails detected.");

    match procfile_web(repo) {
        Some(command) => detection
            .start(&command)
            .note("Your Procfile's `web:` entry is being used as the start command."),
        None => detection.start("bundle exec puma -p $PORT"),
    }
}

/// A site with files to serve and no process to run.
///
/// Worth its own path rather than folding into Node: it needs no runtime, so it
/// cannot cold-start and accrues no compute charge at all. That is a materially
/// better deal than a sleeping container, and plenty of first projects are static.
fn static_site(repo: &Repository) -> Option<Detection> {
    // In the order a built site is usually found, so a repository with both source and
    // output serves the output.
    let roots = ["dist", "build", "public", "out", "_site", "."];

    let root = roots.iter().find(|root| {
        let candidate = if **root == "." {
            "index.html".to_owned()
        } else {
            format!("{root}/index.html")
        };
        repo.has(&candidate)
    })?;

    Some(
        Detection::new(Framework::Static, Builder::Buildpack)
            .sized("nano")
            // nginx always answers at the root, so a real HTTP probe is safe here in a
            // way it is not for an application that may 404 there.
            .probe("/")
            .serving(Site {
                build: false,
                folder: (*root).to_owned(),
            })
            .note(
                format!("Static site detected, serving {root}. No server runs, so there is no compute charge.")
                    .as_str(),
            ),
    )
}

/// A frontend that a build turns into files, served by nginx.
///
/// Installed and built with Bun, which is several times faster than npm at both; the
/// buildpacks then package only the output, served from its root.
fn built_site(repo: &Repository) -> Detection {
    let (tool, output) = build_output(repo);
    Detection::new(Framework::Static, Builder::Buildpack)
        .sized("nano")
        .probe("/")
        .serving(Site {
            build: true,
            folder: output.to_owned(),
        })
        .note(
            format!(
                "{tool} site detected: building with Bun (`bun install`, then `bun run build`) \
                 and serving {output}. No server runs, so there is no compute charge."
            )
            .as_str(),
        )
}

/// Which tool builds this frontend, and the folder it writes the site to.
///
/// Read from the dependencies, because the build script is often just `tsc && vite
/// build` or a wrapper. Vite's `dist` is the default: it is what most new projects
/// use, and the folder name Parcel, Vue CLI and Astro share.
fn build_output(repo: &Repository) -> (&'static str, &'static str) {
    const TOOLS: [(&str, &str, &str); 6] = [
        ("react-scripts", "Create React App", "build"),
        ("gatsby", "Gatsby", "public"),
        ("@sveltejs/kit", "SvelteKit", "build"),
        ("next", "Next.js static export", "out"),
        ("astro", "Astro", "dist"),
        ("vite", "Vite", "dist"),
    ];
    TOOLS
        .iter()
        .find(|(package, ..)| depends_on(repo, package))
        .map_or(("Frontend", "dist"), |(_, tool, output)| (*tool, *output))
}

/// Whether package.json declares a dependency, in either dependency list.
///
/// A framework can be a runtime dependency or a dev dependency depending on how the
/// project was set up, and the distinction says nothing about what it is.
fn depends_on(repo: &Repository, package: &str) -> bool {
    let Some(raw) = repo.read("package.json") else {
        return false;
    };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };

    ["dependencies", "devDependencies"].iter().any(|list| {
        parsed
            .get(list)
            .and_then(|deps| deps.get(package))
            .is_some()
    })
}

/// Whether package.json declares a named script.
///
/// Parsed rather than grepped: `"prebuild"` contains `"build"`, and a repository with
/// a prebuild and no build would otherwise be told to run one that does not exist.
fn has_script(repo: &Repository, name: &str) -> bool {
    let Some(raw) = repo.read("package.json") else {
        return false;
    };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };

    parsed
        .get("scripts")
        .and_then(|scripts| scripts.get(name))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|command| !command.trim().is_empty())
}

/// The `web:` line from a Procfile, if there is one.
fn procfile_web(repo: &Repository) -> Option<String> {
    let contents = repo.read("Procfile")?;

    contents.lines().find_map(|line| {
        let (process, command) = line.split_once(':')?;
        (process.trim() == "web").then(|| command.trim().to_owned())
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn repo(files: &[&str]) -> Repository {
        Repository::new(files.iter().map(|f| (*f).to_owned()))
    }

    const PKG_WITH_BUILD: &str = r#"{"scripts":{"build":"next build","start":"next start"}}"#;

    #[test]
    fn a_dockerfile_wins_over_every_other_signal() {
        // The one absolute rule: a developer who wrote a Dockerfile has already made
        // this decision, and second-guessing them is both wrong and infuriating.
        let everything = repo(&[
            "Dockerfile",
            "next.config.js",
            "artisan",
            "composer.json",
            "manage.py",
            "go.mod",
            "package.json",
            "index.html",
        ]);

        let detection = detect(&everything);
        assert_eq!(detection.framework, Framework::Dockerfile);
        assert_eq!(detection.builder, Builder::Dockerfile);
    }

    #[test]
    fn next_js_is_detected_from_its_config() {
        for config in ["next.config.js", "next.config.mjs", "next.config.ts"] {
            let detection = detect(&repo(&[config, "package.json"]));
            assert_eq!(detection.framework, Framework::Nextjs, "missed {config}");
        }
    }

    #[test]
    fn a_build_script_is_run_only_when_it_exists() {
        let with = Repository::new(["next.config.js".to_owned()])
            .with_file("package.json", PKG_WITH_BUILD);
        assert_eq!(
            detect(&with).build_env.get("BP_NODE_RUN_SCRIPTS"),
            Some(&"build".to_owned())
        );

        let without = Repository::new(["next.config.js".to_owned()])
            .with_file("package.json", r#"{"scripts":{"start":"node server.js"}}"#);
        assert!(
            !detect(&without)
                .build_env
                .contains_key("BP_NODE_RUN_SCRIPTS")
        );
    }

    // The reason package.json is parsed rather than searched: "prebuild" contains
    // "build", and a grep would tell the buildpack to run a script that does not
    // exist.
    #[test]
    fn a_prebuild_script_is_not_a_build_script() {
        let repo = Repository::new(["next.config.js".to_owned()])
            .with_file("package.json", r#"{"scripts":{"prebuild":"rm -rf dist"}}"#);

        assert!(!detect(&repo).build_env.contains_key("BP_NODE_RUN_SCRIPTS"));
    }

    #[test]
    fn an_empty_script_does_not_count() {
        let repo = Repository::new(["next.config.js".to_owned()])
            .with_file("package.json", r#"{"scripts":{"build":"   "}}"#);

        assert!(!detect(&repo).build_env.contains_key("BP_NODE_RUN_SCRIPTS"));
    }

    #[test]
    fn malformed_package_json_does_not_panic() {
        let repo = Repository::new(["next.config.js".to_owned()])
            .with_file("package.json", "{ this is not json");

        // Still Next.js by its config; simply no script configuration.
        assert_eq!(detect(&repo).framework, Framework::Nextjs);
    }

    #[test]
    fn next_js_is_detected_without_a_config_file() {
        // next.config.* is optional, and plenty of projects never add one.
        let repo = Repository::new(["package.json".to_owned()]).with_file(
            "package.json",
            r#"{"dependencies":{"next":"15.0.0","react":"19.0.0"},"scripts":{"start":"next start","build":"next build"}}"#,
        );

        let detection = detect(&repo);
        assert_eq!(detection.framework, Framework::Nextjs);
        assert_eq!(
            detection.build_env.get("BP_NODE_RUN_SCRIPTS"),
            Some(&"build".to_owned())
        );
    }

    #[test]
    fn a_framework_in_dev_dependencies_still_counts() {
        let repo = Repository::new(["package.json".to_owned()])
            .with_file("package.json", r#"{"devDependencies":{"nuxt":"3.0.0"}}"#);

        assert_eq!(detect(&repo).framework, Framework::Nuxt);
    }

    #[test]
    fn a_package_merely_mentioning_next_is_not_next_js() {
        // Substring matching on the file would catch "next-themes" or a script that
        // says "next" and misdetect an unrelated project.
        let repo = Repository::new(["package.json".to_owned()]).with_file(
            "package.json",
            r#"{"dependencies":{"next-themes":"0.3.0"},"scripts":{"start":"node server.js"}}"#,
        );

        assert_eq!(detect(&repo).framework, Framework::Node);
    }

    #[test]
    fn nuxt_is_detected() {
        assert_eq!(
            detect(&repo(&["nuxt.config.ts", "package.json"])).framework,
            Framework::Nuxt
        );
    }

    #[test]
    fn laravel_needs_both_artisan_and_composer() {
        assert_eq!(
            detect(&repo(&["artisan", "composer.json"])).framework,
            Framework::Laravel
        );

        // artisan alone could be anything; composer.json alone is any PHP project.
        assert_ne!(detect(&repo(&["artisan"])).framework, Framework::Laravel);
        assert_ne!(
            detect(&repo(&["composer.json"])).framework,
            Framework::Laravel
        );
    }

    #[test]
    fn laravel_serves_from_public() {
        let detection = detect(&repo(&["artisan", "composer.json"]));

        // Pointing a web server at the project root would expose .env and the whole
        // application source.
        assert_eq!(
            detection.build_env.get("BP_PHP_WEB_DIR"),
            Some(&"public".to_owned())
        );
        assert_eq!(
            detection.build_env.get("BP_PHP_SERVER"),
            Some(&"nginx".to_owned())
        );
    }

    #[test]
    fn laravel_without_a_lock_file_is_blocked_before_building() {
        // The Laravel skeleton gitignores composer.lock, so this is the first thing a
        // new Laravel project hits. Left to run, it fails two minutes later with a
        // stack trace from inside composer's phar.
        let detection = detect(&repo(&["artisan", "composer.json"]));

        let blocker = detection.blocker.expect("expected a blocker");
        assert!(blocker.contains("composer.lock"));
        assert!(
            blocker.contains("composer update"),
            "no action to take: {blocker}"
        );
    }

    #[test]
    fn laravel_with_a_lock_file_builds() {
        let detection = detect(&repo(&["artisan", "composer.json", "composer.lock"]));
        assert!(detection.blocker.is_none());
    }

    #[test]
    fn nothing_else_is_blocked_without_a_reason() {
        for repository in [
            repo(&["next.config.js", "package.json"]),
            repo(&["manage.py", "app/wsgi.py"]),
            repo(&["go.mod"]),
            repo(&["index.html"]),
            repo(&["Dockerfile"]),
        ] {
            assert!(detect(&repository).blocker.is_none());
        }
    }

    #[test]
    fn laravel_says_plainly_that_npm_will_not_run() {
        let detection = detect(&repo(&["artisan", "composer.json", "package.json"]));

        // The failure this prevents is a working site with no styling, which a
        // developer reasonably blames on the platform.
        assert!(
            detection.notes.iter().any(|note| note.contains("npm")),
            "no note about assets: {:?}",
            detection.notes
        );
    }

    #[test]
    fn laravel_beats_node() {
        // A Laravel app with a package.json is Laravel, not Node.
        let detection = Repository::new(
            ["artisan", "composer.json", "package.json"]
                .iter()
                .map(|f| (*f).to_owned()),
        )
        .with_file("package.json", PKG_WITH_BUILD);

        assert_eq!(detect(&detection).framework, Framework::Laravel);
    }

    #[test]
    fn django_derives_its_wsgi_module_from_the_tree() {
        let detection = detect(&repo(&["manage.py", "shop/wsgi.py", "shop/settings.py"]));

        assert_eq!(detection.framework, Framework::Django);
        assert_eq!(
            detection.start_command.as_deref(),
            Some("gunicorn shop.wsgi:application --bind 0.0.0.0:$PORT")
        );
    }

    #[test]
    fn django_passes_through_a_pinned_python_version() {
        let repo = Repository::new(
            ["manage.py", "shop/wsgi.py", ".python-version"]
                .iter()
                .map(|f| (*f).to_owned()),
        )
        .with_file(".python-version", "# The Python version to use.\n3.13\n");

        let detection = detect(&repo);

        // Passed on so an unavailable version fails loudly, rather than the buildpack
        // quietly choosing an older one that the project's own dependencies reject.
        assert_eq!(
            detection.build_env.get("BP_CPYTHON_VERSION"),
            Some(&"3.13".to_owned())
        );
        assert!(detection.notes.iter().any(|note| note.contains("3.13")));
    }

    #[test]
    fn django_without_a_pinned_python_leaves_the_choice_to_the_buildpack() {
        let detection = detect(&repo(&["manage.py", "shop/wsgi.py"]));
        assert!(!detection.build_env.contains_key("BP_CPYTHON_VERSION"));
    }

    #[test]
    fn django_ignores_a_wsgi_py_buried_in_a_dependency() {
        // Guessing from the first match anywhere would pick up a vendored copy and
        // produce a start command that fails on the first request.
        let detection = detect(&repo(&["manage.py", "vendor/other/wsgi.py"]));

        assert_eq!(detection.framework, Framework::Django);
        assert!(detection.start_command.is_none());
        assert!(detection.notes.iter().any(|note| note.contains("Procfile")));
    }

    #[test]
    fn a_procfile_web_entry_overrides_the_derived_command() {
        let repo = Repository::new(
            ["manage.py", "shop/wsgi.py", "Procfile"]
                .iter()
                .map(|f| (*f).to_owned()),
        )
        .with_file(
            "Procfile",
            "release: python manage.py migrate\nweb: daphne shop.asgi:application\n",
        );

        assert_eq!(
            detect(&repo).start_command.as_deref(),
            Some("daphne shop.asgi:application")
        );
    }

    #[test]
    fn a_procfile_command_may_contain_colons() {
        let repo = Repository::new(["go.mod".to_owned(), "Procfile".to_owned()])
            .with_file("Procfile", "web: ./server --listen=0.0.0.0:$PORT");

        // Split on the first colon only, or the command loses everything after it.
        assert_eq!(
            procfile_web(&repo).as_deref(),
            Some("./server --listen=0.0.0.0:$PORT")
        );
    }

    #[test]
    fn rails_falls_back_to_puma() {
        let detection = detect(&repo(&["config/application.rb", "Gemfile"]));

        assert_eq!(detection.framework, Framework::Rails);
        assert_eq!(
            detection.start_command.as_deref(),
            Some("bundle exec puma -p $PORT")
        );
    }

    #[test]
    fn go_is_detected_from_its_module_file() {
        assert_eq!(
            detect(&repo(&["go.mod", "main.go"])).framework,
            Framework::Go
        );
    }

    #[test]
    fn plain_node_needs_a_start_script() {
        let with = Repository::new(["package.json".to_owned()])
            .with_file("package.json", r#"{"scripts":{"start":"node index.js"}}"#);
        assert_eq!(detect(&with).framework, Framework::Node);
    }

    #[test]
    fn a_package_json_with_no_start_script_is_served_statically_if_it_can_be() {
        // A build toolchain with output and no server. Serving it beats producing an
        // image that boots and immediately exits.
        let repo = Repository::new(["package.json".to_owned(), "dist/index.html".to_owned()])
            .with_file("package.json", r#"{"scripts":{"build":"vite build"}}"#);

        // Rebuilt rather than served as committed: a committed dist goes stale.
        let detection = detect(&repo);
        assert_eq!(detection.framework, Framework::Static);
        assert_eq!(
            detection.site.map(|site| site.folder),
            Some("dist".to_owned())
        );
    }

    #[test]
    fn a_vite_app_is_built_and_its_output_served_not_its_source() {
        // As committed: source only. The root index.html loads /src/main.tsx, which a
        // browser cannot run, so serving it is a blank page.
        let repo = Repository::new([
            "package.json".to_owned(),
            "index.html".to_owned(),
            "src/main.tsx".to_owned(),
        ])
        .with_file(
            "package.json",
            r#"{"scripts":{"dev":"vite","build":"tsc && vite build"},"devDependencies":{"vite":"6.0.0"}}"#,
        );

        let detection = detect(&repo);
        assert_eq!(detection.framework, Framework::Static);
        // Built by Bun into dist, which is all the buildpacks are given, so nginx
        // serves it from its root and npm never runs.
        assert_eq!(
            detection.site,
            Some(Site {
                build: true,
                folder: "dist".to_owned()
            })
        );
        assert!(!detection.build_env.contains_key("BP_NODE_RUN_SCRIPTS"));
        assert!(
            detection
                .notes
                .iter()
                .any(|note| note.starts_with("Vite site detected: building with Bun"))
        );
    }

    #[test]
    fn each_build_tool_is_served_from_the_folder_it_writes() {
        for (dependency, output) in [
            ("react-scripts", "build"),
            ("gatsby", "public"),
            ("@sveltejs/kit", "build"),
            ("astro", "dist"),
            ("parcel", "dist"),
        ] {
            let repo = Repository::new(["package.json".to_owned()]).with_file(
                "package.json",
                &format!(r#"{{"scripts":{{"build":"x"}},"dependencies":{{"{dependency}":"1"}}}}"#),
            );
            assert_eq!(
                detect(&repo).site.map(|site| site.folder),
                Some(output.to_owned()),
                "{dependency}"
            );
        }
    }

    #[test]
    fn a_library_is_reported_as_unknown_rather_than_guessed_at() {
        let repo = Repository::new(["package.json".to_owned(), "src/index.ts".to_owned()])
            .with_file("package.json", r#"{"scripts":{"test":"vitest"}}"#);

        let detection = detect(&repo);
        assert_eq!(detection.framework, Framework::Unknown);
        assert!(!detection.notes.is_empty(), "unknown with no explanation");
    }

    #[test]
    fn a_static_site_serves_its_build_output_rather_than_its_source() {
        let detection = detect(&repo(&["index.html", "dist/index.html"]));
        assert_eq!(
            detection.site,
            Some(Site {
                build: false,
                folder: "dist".to_owned()
            })
        );
    }

    #[test]
    fn a_plain_html_page_is_served_from_the_root() {
        let detection = detect(&repo(&["index.html", "styles.css"]));

        assert_eq!(detection.framework, Framework::Static);
        assert_eq!(
            detection.site,
            Some(Site {
                build: false,
                folder: ".".to_owned()
            })
        );
        assert!(
            detection
                .notes
                .iter()
                .any(|note| note.contains("no compute charge"))
        );
    }

    #[test]
    fn an_empty_repository_is_unknown_and_says_so() {
        let detection = detect(&repo(&["README.md", ".gitignore"]));

        assert_eq!(detection.framework, Framework::Unknown);
        assert_eq!(detection.builder, Builder::Buildpack);
        assert!(
            detection
                .notes
                .iter()
                .any(|note| note.contains("Dockerfile"))
        );
    }

    #[test]
    fn sizes_suit_the_framework() {
        // A static site needs enough for nginx; a Node framework boot gets OOM-killed
        // at that size. One default for everything is wrong in both directions.
        assert_eq!(detect(&repo(&["index.html"])).size, "nano");
        assert_eq!(detect(&repo(&["go.mod"])).size, "nano");
        assert_eq!(
            detect(&repo(&["next.config.js", "package.json"])).size,
            "micro"
        );
        assert_eq!(
            detect(&repo(&["artisan", "composer.json", "composer.lock"])).size,
            "micro"
        );
        assert_eq!(detect(&repo(&["config/application.rb"])).size, "small");
    }

    #[test]
    fn only_a_static_site_gets_an_http_probe() {
        // nginx always answers at the root. An application that returns 404 there is
        // running perfectly well, and probing it would restart a healthy pod forever.
        assert_eq!(detect(&repo(&["index.html"])).health_check_path, "/");
        assert_eq!(
            detect(&repo(&["next.config.js", "package.json"])).health_check_path,
            ""
        );
        assert_eq!(
            detect(&repo(&["manage.py", "app/wsgi.py"])).health_check_path,
            ""
        );
    }

    #[test]
    fn every_detection_explains_itself() {
        // A silent assumption is what makes a developer distrust the whole feature.
        let repositories = [
            repo(&["Dockerfile"]),
            repo(&["next.config.js"]),
            repo(&["nuxt.config.ts"]),
            repo(&["artisan", "composer.json"]),
            repo(&["manage.py", "app/wsgi.py"]),
            repo(&["config/application.rb"]),
            repo(&["go.mod"]),
            repo(&["index.html"]),
            repo(&["README.md"]),
        ];

        for repository in repositories {
            let detection = detect(&repository);
            assert!(
                !detection.notes.is_empty(),
                "{:?} produced no explanation",
                detection.framework
            );
        }
    }

    #[test]
    fn detection_is_deterministic() {
        // The order in the function body is the contract. Running it twice on the
        // same input has to agree, whatever order the file set iterates in.
        let repository = repo(&["package.json", "index.html", "go.mod", "manage.py"]);
        assert_eq!(detect(&repository), detect(&repository));
    }
}
