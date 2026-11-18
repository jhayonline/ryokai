# Leptos UI Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a fixture-backed Leptos application that reproduces every current Next.js route, responsive layout, visual state, interaction, accessibility behavior and landing-page animation with no intentional UI difference, while leaving the Next.js application intact.

**Architecture:** A new `apps/web-rs` Leptos SSR/hydration application renders presentation-only view models supplied by session-isolated deterministic fixtures. Rust-owned tooling generates Tailwind input/output and fetches pinned Three.js assets into ignored build directories. A Rust CDP parity harness compares the unchanged Next.js oracle and the Leptos candidate using live scenarios, browser-level interception and immutable reference artifacts.

**Tech Stack:** Rust 2024; Rust 1.88.0; Leptos 0.8.22; cargo-leptos 0.3.11; Axum 0.8; Tailwind standalone 4.3.3; wasm-bindgen/web-sys; Three.js 0.187.0; chromiumoxide 0.9.1; Tokio; Serde; image.

**Spec:** `docs/superpowers/specs/2026-11-18-next-to-leptos-ui-mapping-design.md`

## Global Constraints

- `apps/web` is immutable during this plan and must remain runnable as the reference application.
- No SeaORM, database access, real authentication, provider integration or production backend behavior is implemented in this plan.
- The candidate contains no authored `.css`, `.js`, `.jsx`, `.ts`, `.tsx` or `.mjs` files; generated CSS/JS/WASM and fetched Three.js live only in ignored build directories.
- Tailwind utilities in Leptos `view!` macros reproduce measured values exactly; arbitrary values are required when a current value is not a Tailwind default.
- The required viewports are 1440×1000, 1280×800, 768×1024, 390×844 and 360×800 at DPR 1, plus representative mobile checks at native high DPR.
- Static pixels are exact. Font/canvas pixels may differ by at most 2/255 in one channel on at most 0.05% of pixels only when geometry, wrapping and visible appearance are unchanged.
- Required roles are unauthenticated, observer, engineer, maintainer and owner; normal and reduced-motion modes are both mandatory.
- The Next-generated Archivo, Inter and JetBrains Mono font binaries, descriptors and fallback metrics are the canonical font assets.
- Three.js stays pinned to 0.187.0 and Tailwind to 4.3.3 to match the reference application.
- All new behavior follows test-driven development: add one failing test, observe the expected failure, implement the minimum, then run the focused and complete suites.

## Review Focus

- A release build must reject or ignore fixture scenario selection so preview-only state cannot be exposed as a production control; Task 3 tests this boundary.
- Sign-in `next` values that are external, protocol-relative, malformed or encoded to escape the origin must resolve to the safe dashboard destination; Task 5 tests each class.
- Hydration must not change SSR DOM geometry, duplicate event listeners or trigger mismatch warnings; Tasks 1, 4 and 14 test cold SSR and hydrated output.
- Unmounting navigation, streams, scroll effects and the globe must close listeners, timers, observers, EventSource objects, animation frames and renderer resources; Tasks 8, 13 and 14 test lifecycle counters.
- Long email/repository/domain/secret names and untrusted failure text must remain escaped, usable and within the existing wrapping/overflow behavior; Tasks 4, 7, 9 and 10 include adversarial fixtures.

## Planned File Structure

```text
Cargo.toml                         # UI-era root workspace; workers remain excluded/nested
rust-toolchain.toml                # pinned Rust toolchain and wasm target
UX-CONTRACT.md                     # route, primitive, state and responsive UI contract
apps/web-rs/
  Cargo.toml                       # Leptos/Axum package and cargo-leptos metadata
  src/
    lib.rs                         # hydrate entry and shared exports
    main.rs                        # Axum SSR preview server
    app.rs                         # document shell, router and page dispatch
    route.rs                       # typed route matching and route metadata
    style.rs                       # Rust-owned tokens and generated Tailwind input
    view_models/                   # presentation-only page/component data
    providers/                     # UiProvider and fixture implementation
    fixtures/                      # named deterministic scenarios and action scripts
    ui/primitives/                 # canonical shared UI elements
    ui/auth/                       # auth shell and routes
    ui/console/                    # workspace shell and navigation
    ui/projects/                   # projects, deployments and project detail
    ui/workspace/                  # team, usage, billing and settings
    ui/landing/                    # public landing page and globe
    interop/                       # observers, events, streams and Three.js bindings
  tests/                           # SSR/component/fixture contract tests
tools/ui-xtask/                    # Rust asset/style build and policy verification
tools/ui-parity/                   # Rust CDP capture/compare harness
tests/ui/
  manifest.toml                    # pinned reference revision/tool/assets
  scenarios.toml                   # route/state/role/motion matrix
  reference/                       # immutable screenshots/geometry/a11y artifacts
```

---

### Task 1: Foundation Spike and Reproducible Asset Pipeline

**Files:**
- Create: `Cargo.toml`
- Create: `rust-toolchain.toml`
- Modify: `.gitignore`
- Create: `apps/web-rs/Cargo.toml`
- Create: `apps/web-rs/assets/font-manifest.toml`
- Create: `apps/web-rs/assets/fonts/*.woff2`
- Create: `apps/web-rs/assets/tool-manifest.toml`
- Create: `apps/web-rs/src/lib.rs`
- Create: `apps/web-rs/src/main.rs`
- Create: `apps/web-rs/src/app.rs`
- Create: `apps/web-rs/src/route.rs`
- Create: `apps/web-rs/src/style.rs`
- Create: `apps/web-rs/tests/foundation.rs`
- Create: `tools/ui-xtask/Cargo.toml`
- Create: `tools/ui-xtask/src/main.rs`
- Create: `tools/ui-xtask/src/assets.rs`
- Create: `tools/ui-xtask/src/css.rs`
- Create: `tools/ui-xtask/src/policy.rs`
- Create: `tools/ui-xtask/tests/generation.rs`

**Interfaces:**
- Produces: `route::AppRoute::parse(path: &str) -> AppRoute`
- Produces: `style::tailwind_input(repo_root: &Path) -> String`
- Produces: `ui-xtask assets sync`, `ui-xtask css build`, and `ui-xtask verify-source-policy` commands.
- Produces: SSR `/` placeholder and hydration entry that later tasks replace without changing the server assembly.

- [ ] **Step 1: Write failing foundation and generation tests**

  Add `foundation_renders_metadata_without_hydration_mismatch`, `route_parser_preserves_all_declared_patterns`, `tailwind_input_contains_exact_console_and_landing_tokens`, `asset_manifest_pins_tailwind_4_3_3_three_0_187_0_and_font_hashes`, and `source_policy_rejects_authored_css_or_javascript`.

  ```rust
  #[test]
  fn tailwind_input_contains_exact_console_and_landing_tokens() {
      let input = tailwind_input(Path::new("/repo"));
      assert!(input.contains("--color-ink: #0d0f14"));
      assert!(input.contains("--rx-void: #121214"));
      assert!(input.contains("--rx-coffee: #6f4e37"));
      assert!(input.contains("@source \"/repo/apps/web-rs/src\""));
  }
  ```

- [ ] **Step 2: Run the tests and verify the expected missing-interface failures**

  Run: `cargo test -p ryokai-web-ui -p ryokai-ui-xtask`
  Expected: FAIL because the packages and named interfaces do not exist.

- [ ] **Step 3: Implement the minimal foundation spike**

  Pin Leptos 0.8.22/cargo-leptos 0.3.11/Axum 0.8; generate Tailwind input under `target/ryokai-ui/`; extract and checksum the exact Next font files; fetch checksum-pinned Tailwind and Three.js assets into ignored directories; serve the generated assets from Axum; and prove SSR plus hydration in Chromium. Do not add a tracked stylesheet or script.

- [ ] **Step 4: Verify focused tests, release build and browser hydration**

  Run: `cargo test -p ryokai-web-ui -p ryokai-ui-xtask`
  Expected: PASS.

  Run: `cargo run -p ryokai-ui-xtask -- assets sync && cargo run -p ryokai-ui-xtask -- css build && cargo leptos build --release -p ryokai-web-ui`
  Expected: release server/WASM/CSS/vendor assets under `target/`, with no new tracked CSS/JS.

- [ ] **Step 5: Commit**

  ```bash
  git add Cargo.toml Cargo.lock rust-toolchain.toml .gitignore apps/web-rs tools/ui-xtask
  git commit -m "feat: establish Leptos UI foundation"
  ```

### Task 2: Reference Manifest and Rust Parity Harness

**Files:**
- Create: `UX-CONTRACT.md`
- Create: `tools/ui-parity/Cargo.toml`
- Create: `tools/ui-parity/src/main.rs`
- Create: `tools/ui-parity/src/browser.rs`
- Create: `tools/ui-parity/src/capture.rs`
- Create: `tools/ui-parity/src/compare.rs`
- Create: `tools/ui-parity/src/manifest.rs`
- Create: `tools/ui-parity/src/report.rs`
- Create: `tools/ui-parity/tests/comparison.rs`
- Create: `tests/ui/manifest.toml`
- Create: `tests/ui/scenarios.toml`
- Create: `tests/ui/reference/.gitkeep`

**Interfaces:**
- Consumes: Task 1 preview server and generated assets.
- Produces: `ReferenceManifest::load(path) -> Result<ReferenceManifest, ManifestError>`.
- Produces: `compare_images(reference, candidate, PixelPolicy) -> Comparison` with exact and font/canvas tolerance modes.
- Produces CLI: `ui-parity capture`, `ui-parity compare`, `ui-parity inspect`, each accepting `--filter`, `--origin`, `--manifest` and `--out`.

- [ ] **Step 1: Write failing manifest and image-comparison tests**

  Cover missing source revision/browser/font hashes, exact equality, one-channel delta 2, rejection at delta 3, rejection above 0.05%, geometry mismatch, and session-specific output paths.

  ```rust
  #[test]
  fn font_canvas_policy_accepts_only_the_documented_noise() {
      assert!(compare_images(&reference(), &delta_image(2, 0.0005), PixelPolicy::FontCanvas).passed());
      assert!(!compare_images(&reference(), &delta_image(3, 0.0005), PixelPolicy::FontCanvas).passed());
      assert!(!compare_images(&reference(), &delta_image(2, 0.0006), PixelPolicy::FontCanvas).passed());
  }
  ```

- [ ] **Step 2: Run and observe expected failures**

  Run: `cargo test -p ryokai-ui-parity`
  Expected: FAIL because manifest parsing and comparison do not exist.

- [ ] **Step 3: Implement the CDP harness and initial contract**

  Use chromiumoxide 0.9.1 against pinned/local Chromium. Capture screenshots, critical bounding boxes/computed typography/colors, accessibility snapshots, console errors and the scenario/session identity. Record the five viewports, roles and motion modes in `scenarios.toml`. Document primitive ownership, focus order and responsive shell behavior in `UX-CONTRACT.md`.

- [ ] **Step 4: Verify unit tests and one live reference/candidate smoke scenario**

  Run: `cargo test -p ryokai-ui-parity`
  Expected: PASS.

  Run: `cargo run -p ryokai-ui-parity -- compare --manifest tests/ui/manifest.toml --filter foundation/home`
  Expected: a structured report with screenshot, geometry, accessibility and console sections; an intentional placeholder visual mismatch is reported as a comparison failure, not a harness crash.

- [ ] **Step 5: Commit**

  ```bash
  git add UX-CONTRACT.md tools/ui-parity tests/ui
  git commit -m "test: add Rust UI parity harness"
  ```

### Task 3: Typed View Models and Session-Isolated Fixture Provider

**Files:**
- Create: `apps/web-rs/src/view_models/mod.rs`
- Create: `apps/web-rs/src/view_models/auth.rs`
- Create: `apps/web-rs/src/view_models/console.rs`
- Create: `apps/web-rs/src/view_models/projects.rs`
- Create: `apps/web-rs/src/view_models/workspace.rs`
- Create: `apps/web-rs/src/view_models/landing.rs`
- Create: `apps/web-rs/src/providers/mod.rs`
- Create: `apps/web-rs/src/providers/fixture.rs`
- Create: `apps/web-rs/src/fixtures/mod.rs`
- Create: `apps/web-rs/src/fixtures/catalog.rs`
- Create: `apps/web-rs/src/fixtures/session.rs`
- Create: `apps/web-rs/tests/fixtures.rs`

**Interfaces:**
- Produces: `ScenarioId::parse(&str) -> Result<ScenarioId, ScenarioError>`.
- Produces: `FixtureSessionId`, `FixtureSession`, `PageView`, `UiAction`, `UiActionResult`, and `UiProvider`.
- Produces: `UiProvider::page(&FixtureSessionId, &AppRoute, &ScenarioId) -> Result<PageView, ProviderError>` and `UiProvider::act(&FixtureSessionId, UiAction) -> UiActionResult`.

- [ ] **Step 1: Write failing fixture-contract tests**

  Test all 18 route patterns, the five roles, normal/reduced motion, fixed clock, deterministic IDs, action outcome scripts, session isolation under parallel mutation, unknown scenario rejection, and release-build rejection of query-selected scenarios.

  ```rust
  #[test]
  fn mutable_fixture_state_is_isolated_by_browser_session() {
      let provider = FixtureProvider::for_tests();
      let left = provider.start_session(ScenarioId::parse("billing/payment-pending").unwrap());
      let right = provider.start_session(ScenarioId::parse("billing/payment-pending").unwrap());
      provider.act(&left, UiAction::RetryTopUp);
      assert_ne!(provider.snapshot(&left), provider.snapshot(&right));
  }
  ```

- [ ] **Step 2: Run and verify the missing-type failures**

  Run: `cargo test -p ryokai-web-ui --test fixtures`
  Expected: FAIL because the view models/provider do not exist.

- [ ] **Step 3: Implement the minimal typed fixture system**

  Define presentation-shaped types only. Keep capability booleans explicit rather than deriving visibility from role in components. Seed mutable state by `(FixtureSessionId, ScenarioId)` and compile query scenario selection only for debug/test features.

- [ ] **Step 4: Run focused and complete suites**

  Run: `cargo test -p ryokai-web-ui --test fixtures && cargo test --workspace`
  Expected: PASS, including concurrent session isolation.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/view_models apps/web-rs/src/providers apps/web-rs/src/fixtures apps/web-rs/tests/fixtures.rs
  git commit -m "feat: add deterministic UI fixture provider"
  ```

### Task 4: Document Shell and Canonical UI Primitives

**Files:**
- Modify: `apps/web-rs/src/app.rs`
- Create: `apps/web-rs/src/ui/mod.rs`
- Create: `apps/web-rs/src/ui/primitives/mod.rs`
- Create: `apps/web-rs/src/ui/primitives/button.rs`
- Create: `apps/web-rs/src/ui/primitives/field.rs`
- Create: `apps/web-rs/src/ui/primitives/feedback.rs`
- Create: `apps/web-rs/src/ui/primitives/plate.rs`
- Create: `apps/web-rs/src/ui/primitives/status.rs`
- Create: `apps/web-rs/src/ui/primitives/figure.rs`
- Create: `apps/web-rs/tests/primitives.rs`
- Modify: `UX-CONTRACT.md`

**Interfaces:**
- Consumes: Task 1 tokens/fonts and Task 3 failure/status view models.
- Produces: `Button`, `ButtonLink`, `Field`, `PasswordField`, `SelectField`, `FormProblem`, `InlineProblem`, `Plate`, `RowList`, `DataRow`, `StatusMark`, and `Figure` components.
- Produces: canonical document title template, metadata and generated asset links.

- [ ] **Step 1: Write failing SSR and adversarial-content tests**

  Assert exact semantic tags, labels, class strings, disabled/invalid attributes, alert roles, escaped untrusted failure text, long-value wrapping hooks, font variables, metadata and asset URLs.

  ```rust
  #[test]
  fn form_problem_escapes_untrusted_failure_copy() {
      let html = render_to_string(|| view! { <FormProblem message="<script>alert(1)</script>"/> });
      assert!(html.contains("role=\"alert\""));
      assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
      assert!(!html.contains("<script>"));
  }
  ```

- [ ] **Step 2: Run and observe missing-component failures**

  Run: `cargo test -p ryokai-web-ui --test primitives`
  Expected: FAIL because the canonical components do not exist.

- [ ] **Step 3: Implement primitives with measured Tailwind utilities**

  Translate values from the oracle exactly; do not generalize intentionally different elements. Generate any required base/font declarations through `style.rs`, never a tracked stylesheet.

- [ ] **Step 4: Verify tests and primitive browser snapshots**

  Run: `cargo test -p ryokai-web-ui --test primitives && cargo run -p ryokai-ui-parity -- compare --filter primitives`
  Expected: PASS with no SSR/hydration geometry change.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/app.rs apps/web-rs/src/ui apps/web-rs/tests/primitives.rs UX-CONTRACT.md
  git commit -m "feat: port canonical UI primitives"
  ```

### Task 5: Authentication Shell and Public Account Routes

**Files:**
- Create: `apps/web-rs/src/ui/auth/mod.rs`
- Create: `apps/web-rs/src/ui/auth/shell.rs`
- Create: `apps/web-rs/src/ui/auth/sign_in.rs`
- Create: `apps/web-rs/src/ui/auth/sign_up.rs`
- Create: `apps/web-rs/src/ui/auth/recovery.rs`
- Create: `apps/web-rs/src/ui/auth/verification.rs`
- Modify: `apps/web-rs/src/app.rs`
- Create: `apps/web-rs/tests/auth_routes.rs`
- Modify: `tests/ui/scenarios.toml`
- Modify: `UX-CONTRACT.md`

**Interfaces:**
- Consumes: Task 3 `AuthPageView`/fixture actions and Task 4 fields/buttons/problems.
- Produces: `safe_destination(next: Option<&str>) -> String` so every safe internal
  path is preserved exactly, including paths outside the currently recognized router.
- Produces routes: `/sign-in`, `/sign-up`, `/forgot-password`, `/reset-password`, `/verify-email`, `/accept-invitation`, `/dashboard`, `/dashboard/no-workspace`.

- [ ] **Step 1: Write failing route/state and safe-destination tests**

  Cover every state in the spec plus `/ok`, `//evil`, `https://evil`, encoded protocol-relative input, malformed percent encoding, missing tokens, password mismatch and long email overflow.

  ```rust
  #[test]
  fn sign_in_next_never_leaves_the_origin() {
      assert_eq!(safe_destination(Some("/ok")), "/ok");
      for unsafe_next in ["//evil.test", "https://evil.test", "%2F%2Fevil.test", "%ZZ"] {
          assert_eq!(safe_destination(Some(unsafe_next)), "/dashboard");
      }
  }
  ```

- [ ] **Step 2: Run and verify expected failures**

  Run: `cargo test -p ryokai-web-ui --test auth_routes`
  Expected: FAIL because auth routes and `safe_destination` do not exist.

- [ ] **Step 3: Port auth markup and fixture-backed actions**

  Preserve exact copy, split-shell responsive behavior, autocomplete/input modes, busy labels, validation placement, preview-closed states and redirect destinations.

- [ ] **Step 4: Verify Rust tests and all auth parity scenarios**

  Run: `cargo test -p ryokai-web-ui --test auth_routes && cargo run -p ryokai-ui-parity -- compare --filter auth/`
  Expected: PASS at all five viewports and both motion modes where applicable.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/auth apps/web-rs/src/app.rs apps/web-rs/tests/auth_routes.rs tests/ui/scenarios.toml UX-CONTRACT.md
  git commit -m "feat: port authentication UI"
  ```

### Task 6: Console Shell, Workspace Navigation and Routing

**Files:**
- Create: `apps/web-rs/src/ui/console/mod.rs`
- Create: `apps/web-rs/src/ui/console/shell.rs`
- Create: `apps/web-rs/src/ui/console/page.rs`
- Create: `apps/web-rs/src/ui/console/nav.rs`
- Create: `apps/web-rs/src/ui/console/switcher.rs`
- Create: `apps/web-rs/src/ui/console/tabs.rs`
- Create: `apps/web-rs/src/interop/events.rs`
- Modify: `apps/web-rs/src/app.rs`
- Create: `apps/web-rs/tests/console_shell.rs`
- Modify: `tests/ui/scenarios.toml`
- Modify: `UX-CONTRACT.md`

**Interfaces:**
- Consumes: Task 3 `ConsoleView`, workspace choices and explicit capability flags.
- Produces: `ConsoleShell`, `ConsolePage`, `WorkspaceNav`, `WorkspaceSwitcher`, `WorkspaceTabs`.
- Produces: `events::ListenerGuard` whose `Drop` removes browser listeners.

- [ ] **Step 1: Write failing role, navigation and cleanup tests**

  Assert exact rail/header structure, unverified banner, desktop/phone sign-out placement, capability-filtered links for every role, `aria-current`, menu roles, click-outside/Escape dismissal and listener cleanup after unmount.

  ```rust
  #[test]
  fn observer_navigation_includes_every_observer_level_destination() {
      let html = render_console(RoleFixture::Observer, AppRoute::WorkspaceProjects("acme".into()));
      assert!(html.contains(">Team<"));
      assert!(html.contains(">Usage<"));
      assert!(html.contains(">Billing<"));
      assert!(html.contains(">Settings<"));
  }
  ```

- [ ] **Step 2: Run and observe expected failures**

  Run: `cargo test -p ryokai-web-ui --test console_shell`
  Expected: FAIL because console components do not exist.

- [ ] **Step 3: Implement the responsive shell and navigation**

  Port the current dark rail/light work surface exactly, including sticky behavior and switcher interaction. Use typed guards for every document/window listener.

- [ ] **Step 4: Verify component tests and console-shell parity**

  Run: `cargo test -p ryokai-web-ui --test console_shell && cargo run -p ryokai-ui-parity -- compare --filter console/shell`
  Expected: PASS for observer, engineer, maintainer and owner at all viewports.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/console apps/web-rs/src/interop apps/web-rs/src/app.rs apps/web-rs/tests/console_shell.rs tests/ui/scenarios.toml UX-CONTRACT.md
  git commit -m "feat: port workspace console shell"
  ```

### Task 7: Projects List and Repository Connection

**Files:**
- Create: `apps/web-rs/src/ui/projects/mod.rs`
- Create: `apps/web-rs/src/ui/projects/list.rs`
- Create: `apps/web-rs/src/ui/projects/connect.rs`
- Modify: `apps/web-rs/src/app.rs`
- Create: `apps/web-rs/tests/projects.rs`
- Modify: `tests/ui/scenarios.toml`

**Interfaces:**
- Consumes: Task 3 `ProjectsPageView`/`ConnectRepositoryView` and fixture actions; Task 6 console shell.
- Produces: `ProjectsPage`, `ProjectList`, `ConnectRepositoryPage`, `RepositoryPicker`.

- [ ] **Step 1: Write failing project-list and connection tests**

  Cover empty with/without create capability, populated list/grid, query/no matches, every status, GitHub unavailable/install-required/repository-list states, connecting/failure, and very long repository names.

  ```rust
  #[test]
  fn project_search_preserves_order_and_reports_no_matches() {
      let view = ProjectListState::new(project_fixture()).with_query("missing");
      assert!(view.matches().is_empty());
      assert_eq!(view.empty_message(), Some("No project matches “missing”."));
  }
  ```

- [ ] **Step 2: Run and verify expected failures**

  Run: `cargo test -p ryokai-web-ui --test projects`
  Expected: FAIL because project components do not exist.

- [ ] **Step 3: Port projects and repository-picker UI**

  Preserve list ordering, list/grid toggle, search behavior, empty copy, status marks, action ownership and success destinations.

- [ ] **Step 4: Verify tests and project-route parity**

  Run: `cargo test -p ryokai-web-ui --test projects && cargo run -p ryokai-ui-parity -- compare --filter projects/`
  Expected: PASS.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/projects apps/web-rs/src/app.rs apps/web-rs/tests/projects.rs tests/ui/scenarios.toml
  git commit -m "feat: port projects UI"
  ```

### Task 8: Deployment List, Detail and Build-Log Lifecycle

**Files:**
- Create: `apps/web-rs/src/ui/projects/deployments.rs`
- Create: `apps/web-rs/src/ui/projects/build_log.rs`
- Create: `apps/web-rs/src/interop/stream.rs`
- Modify: `apps/web-rs/src/app.rs`
- Create: `apps/web-rs/tests/deployments.rs`
- Create: `apps/web-rs/tests/stream_lifecycle.rs`
- Modify: `tests/ui/scenarios.toml`

**Interfaces:**
- Consumes: Task 3 deployment/log view models and scripted stream events.
- Produces: `DeploymentsPage`, `DeploymentPage`, `BuildLog`.
- Produces: `StreamClient` trait and `StreamGuard`; dropping a guard closes stream and fallback timer exactly once.

- [ ] **Step 1: Write failing deployment and stream tests**

  Cover empty/populated lists, all statuses/failures, not-found detail, detected/undetected framework, static/following logs, ordered cursor append, recoverable reconnect, closed-stream polling, bottom-following and unmount cleanup counters.

  ```rust
  #[test]
  fn dropping_build_log_closes_stream_and_poll_timer_once() {
      let counters = LifecycleCounters::default();
      let log = BuildLogHarness::mount(scripted_stream(), counters.clone());
      drop(log);
      assert_eq!(counters.stream_closes(), 1);
      assert_eq!(counters.timer_cancels(), 1);
  }
  ```

- [ ] **Step 2: Run and observe expected failures**

  Run: `cargo test -p ryokai-web-ui --test deployments --test stream_lifecycle`
  Expected: FAIL because deployment and stream interfaces do not exist.

- [ ] **Step 3: Port deployment pages and build logs**

  Preserve exact copy, metadata, failure placement, line rendering and current EventSource/fallback semantics using fixture-scripted streams.

- [ ] **Step 4: Verify tests and deployment parity**

  Run: `cargo test -p ryokai-web-ui --test deployments --test stream_lifecycle && cargo run -p ryokai-ui-parity -- compare --filter deployments/`
  Expected: PASS with zero live stream/timer handles after unmount scenarios.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/projects apps/web-rs/src/interop/stream.rs apps/web-rs/src/app.rs apps/web-rs/tests tests/ui/scenarios.toml
  git commit -m "feat: port deployment and build log UI"
  ```

### Task 9: Project Summary, Sleep, Domain and Datastore Panels

**Files:**
- Create: `apps/web-rs/src/ui/projects/detail.rs`
- Create: `apps/web-rs/src/ui/projects/sleep.rs`
- Create: `apps/web-rs/src/ui/projects/domains.rs`
- Create: `apps/web-rs/src/ui/projects/datastores.rs`
- Create: `apps/web-rs/tests/project_operations.rs`
- Modify: `tests/ui/scenarios.toml`

**Interfaces:**
- Consumes: Task 3 project/sleep/domain/datastore view models and fixture actions.
- Produces: `ProjectPage`, `ServiceSummary`, `SleepPanel`, `DomainPanel`, `DatastorePanel`.

- [ ] **Step 1: Write failing project-panel tests**

  Cover service status/revision/address, sleep blocker/reserved/measurements, every domain verification/certificate state and action, datastore empty/add/status/failure/delete/restore states, capability gating and long domain/failure text.

  ```rust
  #[test]
  fn read_only_project_panels_keep_information_and_remove_mutations() {
      let html = render_project_operations(project_operations_fixture().read_only());
      assert!(html.contains("Domains"));
      assert!(html.contains("Datastores"));
      assert!(!html.contains("Add domain"));
      assert!(!html.contains("Create datastore"));
  }
  ```

- [ ] **Step 2: Run and verify expected failures**

  Run: `cargo test -p ryokai-web-ui --test project_operations`
  Expected: FAIL because project operational panels do not exist.

- [ ] **Step 3: Port the summary and operational panels**

  Preserve panel order, action forms, copy, relative-time output, DNS records/notes, restore constraints, busy ownership and refresh-equivalent fixture updates.

- [ ] **Step 4: Verify tests and operational-panel parity**

  Run: `cargo test -p ryokai-web-ui --test project_operations && cargo run -p ryokai-ui-parity -- compare --filter project/operations`
  Expected: PASS.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/projects apps/web-rs/tests/project_operations.rs tests/ui/scenarios.toml
  git commit -m "feat: port project operations UI"
  ```

### Task 10: Metrics, Revisions, Runtime Logs and Secrets

**Files:**
- Create: `apps/web-rs/src/ui/projects/metrics.rs`
- Create: `apps/web-rs/src/ui/projects/revisions.rs`
- Create: `apps/web-rs/src/ui/projects/runtime_log.rs`
- Create: `apps/web-rs/src/ui/projects/secrets.rs`
- Create: `apps/web-rs/tests/project_observability.rs`
- Modify: `apps/web-rs/tests/stream_lifecycle.rs`
- Modify: `tests/ui/scenarios.toml`

**Interfaces:**
- Consumes: Task 8 `StreamClient`/`StreamGuard`; Task 3 metrics/revisions/log/secrets models and actions.
- Produces: `EnvironmentMetrics`, `RevisionList`, `RuntimeLog`, `SecretsEditor`.

- [ ] **Step 1: Write failing observability and secret tests**

  Cover 1h/6h/24h, initial/refresh/unavailable metrics, threshold warnings, revision rollback, runtime stream opt-in/order/error/cleanup, capability-based section visibility, reveal/write gating, add/remove/save/version feedback, escaped failures and long secret names.

  ```rust
  #[test]
  fn secret_capabilities_control_section_reveal_and_write_independently() {
      assert!(!render_secrets(Capabilities::none()).contains("Environment variables"));
      assert!(render_secrets(Capabilities::secret_list()).contains("Environment variables"));
      assert!(!render_secrets(Capabilities::secret_list()).contains("Reveal"));
      assert!(render_secrets(Capabilities::secret_read()).contains("Reveal"));
  }
  ```

- [ ] **Step 2: Run and observe expected failures**

  Run: `cargo test -p ryokai-web-ui --test project_observability --test stream_lifecycle`
  Expected: FAIL because observability components do not exist.

- [ ] **Step 3: Port observability and secrets components**

  Preserve the 30-second metrics cadence, unavailable-vs-zero semantics, warning thresholds, minted-stream abstraction, next-deploy disclosure and all capability gates.

- [ ] **Step 4: Verify tests and project-detail parity**

  Run: `cargo test -p ryokai-web-ui --test project_observability --test stream_lifecycle && cargo run -p ryokai-ui-parity -- compare --filter project/observability`
  Expected: PASS with no timer/stream handles after unmount.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/projects apps/web-rs/tests tests/ui/scenarios.toml
  git commit -m "feat: port project observability UI"
  ```

### Task 11: Team, Usage, Billing and Settings

**Files:**
- Create: `apps/web-rs/src/ui/workspace/mod.rs`
- Create: `apps/web-rs/src/ui/workspace/team.rs`
- Create: `apps/web-rs/src/ui/workspace/usage.rs`
- Create: `apps/web-rs/src/ui/workspace/billing.rs`
- Create: `apps/web-rs/src/ui/workspace/settings.rs`
- Create: `apps/web-rs/tests/workspace_pages.rs`
- Modify: `apps/web-rs/src/app.rs`
- Modify: `tests/ui/scenarios.toml`

**Interfaces:**
- Consumes: Task 3 team/usage/billing/settings models and actions; Task 4 primitives; Task 6 console shell.
- Produces: `TeamPage`, `TeamList`, `UsagePage`, `BillingPage`, `TopUpForm`, `SettingsPage`, `RenameWorkspace`, `SignOutEverywhere`.

- [ ] **Step 1: Write failing workspace-page tests**

  Cover all member roles and protections, invites/mutations/removal redirect, usage unavailable/empty/populated tables, no-wallet/budget/statement/payment states, amount/channel/phone/pending/retry/error top-up states, rename allowed/read-only/saved/failure, verified/unverified account and sign-out confirmation.

  ```rust
  #[test]
  fn billing_uses_exact_micropesewa_formatting() {
      assert_eq!(format_micropesewas(69_444), "₵0.0006");
      assert_eq!(format_micropesewas(100_000_000), "₵1.00");
      assert_eq!(format_micropesewas(-500_000_000), "-₵5.00");
  }
  ```

- [ ] **Step 2: Run and verify expected failures**

  Run: `cargo test -p ryokai-web-ui --test workspace_pages`
  Expected: FAIL because workspace pages do not exist.

- [ ] **Step 3: Port workspace administration pages**

  Preserve exact cedi/pesewa formatting, timestamp rounding, tables, capability gates, feedback placement, provider-redirect representation and current responsive behavior.

- [ ] **Step 4: Verify tests and workspace parity**

  Run: `cargo test -p ryokai-web-ui --test workspace_pages && cargo run -p ryokai-ui-parity -- compare --filter workspace/`
  Expected: PASS for every role and viewport.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/workspace apps/web-rs/src/app.rs apps/web-rs/tests/workspace_pages.rs tests/ui/scenarios.toml
  git commit -m "feat: port workspace administration UI"
  ```

### Task 12: Landing Page Static Structure and Responsive Layout

**Files:**
- Create: `apps/web-rs/src/ui/landing/mod.rs`
- Create: `apps/web-rs/src/ui/landing/marks.rs`
- Create: `apps/web-rs/src/ui/landing/nav.rs`
- Create: `apps/web-rs/src/ui/landing/hero.rs`
- Create: `apps/web-rs/src/ui/landing/frameworks.rs`
- Create: `apps/web-rs/src/ui/landing/argument.rs`
- Create: `apps/web-rs/src/ui/landing/reel.rs`
- Create: `apps/web-rs/src/ui/landing/rates.rs`
- Create: `apps/web-rs/src/ui/landing/reasons.rs`
- Create: `apps/web-rs/src/ui/landing/answers.rs`
- Create: `apps/web-rs/src/ui/landing/brief.rs`
- Create: `apps/web-rs/src/ui/landing/footer.rs`
- Create: `apps/web-rs/tests/landing_structure.rs`
- Modify: `apps/web-rs/src/app.rs`
- Modify: `tests/ui/scenarios.toml`

**Interfaces:**
- Consumes: Task 3 landing price/wake models and Task 4 document/primitives.
- Produces: `LandingPage` and the exact section order `Nav`, `Hero`, `Frameworks`, `Argument`, `Reel`, `Rates`, `Reasons`, `Answers`, `Brief`, `Footer`.

- [ ] **Step 1: Write failing landing-structure tests**

  Assert exact section order/IDs, headings/copy, links, framework options, rates, reasons tabs/panels, brief pressed states, footer content and semantic roles. Add responsive geometry expectations for each required viewport with motion held at initial state.

  ```rust
  #[test]
  fn landing_sections_remain_in_oracle_order() {
      let html = render_landing(landing_fixture());
      assert_in_order(&html, &["rx-nav", "rx-hero", "stacks", "work", "rates", "why", "start", "rx-footer"]);
  }
  ```

- [ ] **Step 2: Run and observe expected failures**

  Run: `cargo test -p ryokai-web-ui --test landing_structure`
  Expected: FAIL because landing components do not exist.

- [ ] **Step 3: Port static landing markup and exact Tailwind layout**

  Translate the current landing CSS values section by section into view utilities and generated declarations. Preserve 1080/920/680/620 breakpoints and the existing height-dependent layout rule.

- [ ] **Step 4: Verify tests and static landing parity**

  Run: `cargo test -p ryokai-web-ui --test landing_structure && cargo run -p ryokai-ui-parity -- compare --filter landing/static`
  Expected: PASS except for explicitly deferred globe/motion checkpoints.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/ui/landing apps/web-rs/src/app.rs apps/web-rs/tests/landing_structure.rs tests/ui/scenarios.toml
  git commit -m "feat: port landing page structure"
  ```

### Task 13: Landing Interactions, Motion and Three.js/WASM Globe

**Files:**
- Create: `apps/web-rs/src/interop/observer.rs`
- Create: `apps/web-rs/src/interop/animation.rs`
- Create: `apps/web-rs/src/interop/three.rs`
- Create: `apps/web-rs/src/ui/landing/globe.rs`
- Modify: `apps/web-rs/src/ui/landing/nav.rs`
- Modify: `apps/web-rs/src/ui/landing/frameworks.rs`
- Modify: `apps/web-rs/src/ui/landing/argument.rs`
- Modify: `apps/web-rs/src/ui/landing/reasons.rs`
- Modify: `apps/web-rs/src/ui/landing/brief.rs`
- Create: `apps/web-rs/tests/landing_behavior.rs`
- Create: `apps/web-rs/tests/browser_lifecycle.rs`
- Modify: `tests/ui/scenarios.toml`

**Interfaces:**
- Consumes: Task 1 pinned raw Three.js module and Task 6 listener guards.
- Produces: `ObserverGuard`, `AnimationFrameGuard`, `GlobeController::mount(host) -> Result<GlobeController, GlobeError>` and deterministic motion-checkpoint hooks available only in debug/test builds.

- [ ] **Step 1: Write failing behavior/formula/lifecycle tests**

  Cover nav room/active/progress calculation and drawer lock/Escape, framework selection, Argument scroll formula, Reasons pinned travel/tab/progress/click-to-scroll, brief toggles, reduced-motion completed states, globe DPR cap, resize/visibility/pointer behavior and exact one-time cancellation/disposal on unmount.

  ```rust
  #[test]
  fn globe_caps_dpr_and_disposes_every_resource_once() {
      let mut globe = GlobeHarness::mount(3.0);
      assert_eq!(globe.renderer_pixel_ratio(), 2.0);
      globe.unmount();
      assert_eq!(globe.lifecycle().animation_cancels(), 1);
      assert_eq!(globe.lifecycle().observer_disconnects(), 2);
      assert_eq!(globe.lifecycle().renderer_disposals(), 1);
  }
  ```

- [ ] **Step 2: Run and verify expected failures**

  Run: `cargo test -p ryokai-web-ui --test landing_behavior --test browser_lifecycle`
  Expected: FAIL because observer/animation/globe interfaces do not exist.

- [ ] **Step 3: Port motion formulae and Three.js scene through Rust bindings**

  Copy the existing numeric geometry, masks, shaders, camera, colors, animation timing and event semantics into Rust. Bind to `/vendor/three.module.min.js` as a fetched raw module; add no wrapper JavaScript. Every browser resource is owned by an RAII guard.

- [ ] **Step 4: Verify behavior tests and deterministic motion/globe parity**

  Run: `cargo test -p ryokai-web-ui --test landing_behavior --test browser_lifecycle && cargo run -p ryokai-ui-parity -- compare --filter landing/interactive`
  Expected: PASS at named animation frames, normal/reduced motion and all required viewports; lifecycle counters return to zero after remount cycles.

- [ ] **Step 5: Commit**

  ```bash
  git add apps/web-rs/src/interop apps/web-rs/src/ui/landing apps/web-rs/tests tests/ui/scenarios.toml
  git commit -m "feat: port landing interactions and globe"
  ```

### Task 14: Complete Matrix, Cross-Browser Checks and UI-Phase Gate

**Files:**
- Modify: `tests/ui/manifest.toml`
- Modify: `tests/ui/scenarios.toml`
- Create/Modify: `tests/ui/reference/**`
- Modify: `tools/ui-parity/src/report.rs`
- Create: `tools/ui-parity/tests/matrix.rs`
- Modify: `UX-CONTRACT.md`
- Create: `docs/superpowers/reports/2026-11-18-leptos-ui-parity.md`

**Interfaces:**
- Consumes: every prior route/component/scenario and the Task 2 harness.
- Produces: one machine-readable and human-readable parity report with no unapproved differences.
- Produces: immutable reference artifacts for server/provider states that cannot be reproduced without modifying Next.

- [ ] **Step 1: Write the failing matrix-completeness test**

  Assert that every route/state in the spec is represented, every required role/viewport/motion combination is scheduled, every immutable artifact has a hash/source revision, every interactive component has keyboard/focus checks, and every browser-resource owner has an unmount scenario.

  ```rust
  #[test]
  fn matrix_covers_every_required_dimension() {
      let matrix = Matrix::load("tests/ui/scenarios.toml").unwrap();
      assert_eq!(matrix.viewport_set(), required_viewports());
      assert_eq!(matrix.role_set(), required_roles());
      assert!(matrix.every_route_has_normal_and_reduced_motion());
      assert!(matrix.missing_spec_states().is_empty(), "{:?}", matrix.missing_spec_states());
  }
  ```

- [ ] **Step 2: Run and verify the matrix reports all missing coverage**

  Run: `cargo test -p ryokai-ui-parity --test matrix`
  Expected: FAIL listing any missing route/state combinations rather than a generic count mismatch.

- [ ] **Step 3: Complete baselines, reports and the durable UX contract**

  Capture live/immutable reference artifacts under the pinned manifest; add remaining interaction scripts; record any renderer-only tolerated pixels; and update `UX-CONTRACT.md` with final canonical primitives, responsive behavior and ownership. No difference may be labeled intentional.

- [ ] **Step 4: Run the complete UI gate**

  Run: `cargo fmt --all --check`
  Expected: PASS.

  Run: `cargo clippy --workspace --exclude ryokai-web-ui --all-targets -- -D warnings`
  Expected: PASS for the native tools.

  Run: `cargo clippy -p ryokai-web-ui --no-default-features --features ssr --all-targets -- -D warnings`
  Expected: PASS for the native SSR target.

  Run: `cargo clippy -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown -- -D warnings`
  Expected: PASS for the browser target without combining mutually exclusive features.

  Run: `cargo test --workspace`
  Expected: PASS.

  Run: `cargo run -p ryokai-ui-xtask -- verify-source-policy`
  Expected: PASS with zero authored CSS/JS/TS files in the Rust UI.

  Run: `cargo leptos build --release -p ryokai-web-ui`
  Expected: PASS from a clean generated-asset directory.

  Run: `cargo run -p ryokai-ui-parity -- compare --manifest tests/ui/manifest.toml`
  Expected: PASS for the complete Chromium matrix; Firefox/Edge functional smoke results and the required Safari/macOS gate are recorded in the report when infrastructure is available.

  Run: `git status --short apps/web`
  Expected: no modifications; the Next oracle remains intact.

- [ ] **Step 5: Commit**

  ```bash
  git add tests/ui tools/ui-parity UX-CONTRACT.md docs/superpowers/reports/2026-11-18-leptos-ui-parity.md
  git commit -m "test: certify Leptos UI parity"
  ```

## Plan Self-Review

- **Spec coverage:** Tasks 1–3 cover foundation, no-CSS/no-JS assets, fixtures and the oracle harness; Tasks 4–11 cover every auth/console/product route and state; Tasks 12–13 cover the complete landing page, motion and globe; Task 14 covers the full acceptance matrix and manual review artifact.
- **Step scan:** Every task has one red test step, one observed-failure step, one bounded implementation step, one focused/full verification step and one commit boundary.
- **Type consistency:** `AppRoute` originates in Task 1; `PageView`/`UiProvider`/actions originate in Task 3; primitives in Task 4; listener/stream/observer guards are introduced before their consumers.
- **Review Focus coverage:** release fixture isolation is in Task 3, safe redirects in Task 5, hydration in Tasks 1/4/14, lifecycle cleanup in Tasks 8/13/14 and adversarial content across Tasks 4/7/9/10.
- **Proportion:** The plan fixes file/interface/test boundaries without transcribing component bodies; exact visual declarations continue to come from the approved mapping and oracle.
