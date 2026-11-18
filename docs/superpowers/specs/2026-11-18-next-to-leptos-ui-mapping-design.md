# Next.js to Leptos UI Mapping Design

Status: Draft for approval

## Purpose

This document defines the UI-only phase of Ryokai's Rust migration. The objective is
an observable 1:1 reproduction of the current Next.js interface in Leptos before any
backend replacement begins.

The existing application at `apps/web` is the visual and behavioral oracle. It remains
intact, runnable, and available at a separate local origin throughout this phase. The
new Leptos application is built beside it. Passing this phase means the Leptos route
tree, pixels, interaction states, accessibility behavior, responsive layouts and
motion match the oracle. It does not mean the Rust backend is complete or that the
Next.js source may be deleted.

## Settled boundaries

- This phase changes no Next.js product code and no production backend behavior.
- The Leptos preview uses typed deterministic fixtures, not the Next.js API.
- The fixture layer exists to expose every visible state on demand. It is test and
  preview infrastructure, not a temporary production architecture.
- The later Rust backend implements the same view-model provider traits. Swapping a
  fixture provider for a production provider must not change component markup, copy,
  classes, or interaction contracts.
- All Leptos application and browser behavior is authored in Rust.
- Tailwind utility classes are used in `view!` macros. There are no authored `.css`
  files. Tailwind input and exceptional declarations are emitted into the build
  directory from Rust-owned configuration, then compiled into an ignored asset.
- Three.js remains the renderer for the landing globe. Rust owns its setup, scene,
  events, animation loop, resize/visibility observers and disposal through WebAssembly
  bindings. Generated JavaScript and fetched Three.js files are ignored build assets.
- Existing copy, information architecture, visual hierarchy and interaction behavior
  are authoritative. This is a port, not a redesign or cleanup pass.
- The reference manifest pins the browser build, Tailwind and Three.js versions, font
  binaries/descriptors, viewport, DPR, clock and source revision used for each baseline.

## Source inventory

The oracle currently contains 18 page routes, 65 page/component TSX files, 32 hydrated
client components, 856 class assignments and 3,733 lines of authored CSS. Its two
deliberately different visual rooms are preserved:

1. the public landing/auth experience, built from void, paper and coffee tones with
   Archivo, Inter and JetBrains Mono; and
2. the authenticated console, built from a dark navigation rail and restrained white
   working surface with cedi, charge, failure and work status colors.

The root `DESIGN.md` remains the design authority. This mapping records implementation
ownership but does not replace those visual decisions.

## Leptos UI architecture

The UI crate is divided by responsibility rather than by route file alone:

- `app`: router, document metadata, font loading, SSR shell and hydration entry;
- `ui/primitives`: buttons, links, fields, validation messages, status marks, rows,
  plates, figures and page headers whose observable variants already exist;
- `ui/auth`: the split authentication shell and auth forms;
- `ui/console`: workspace frame, switcher, navigation, tabs and console page shell;
- `ui/projects`: project list/detail, deployments, revisions, logs, domains, datastores,
  metrics, sleep and secrets;
- `ui/workspace`: team, usage, billing and settings;
- `ui/landing`: the public page sections and Three.js globe;
- `view_models`: presentation-shaped serializable types with no SeaORM dependency;
- `providers`: a `UiProvider` family of traits, with a deterministic fixture
  implementation during this phase;
- `fixtures`: named scenario data and deterministic clock/stream controls;
- `interop`: browser observers, events, SSE abstraction and Three.js bindings;
- `style`: Rust-owned Tailwind token and generated stylesheet-input definitions.

Components receive view models and capability flags. They do not infer authorization
from roles and do not call database or ORM types. Route loaders request a complete page
view from the active provider. Mutating controls call narrow action traits; the fixture
implementation updates in-memory scenario state so loading, success, error and redirect
behavior can be compared before a real backend exists.

## Route mapping

| Next route | Leptos route/component | Required oracle states |
|---|---|---|
| `/` | `LandingPage` | full data, wake data unavailable, desktop/tablet/mobile, normal/reduced motion, nav open/closed, every Reasons tab and framework selection |
| `/sign-in` | `SignInPage` + `AuthShell` | idle, busy, field/server/offline failure, safe `next` redirect, preview-closed state |
| `/sign-up` | `SignUpPage` + `AuthShell` | idle, busy, validation/server/offline failure, success redirect, preview-closed state |
| `/forgot-password` | `ForgotPasswordPage` | idle, busy, sent, validation/server/offline failure |
| `/reset-password?token=` | `ResetPasswordPage` | missing token, idle, mismatch, busy, invalid/expired token, done |
| `/verify-email?token=` | `VerifyEmailPage` | missing token, working, verified, invalid |
| `/accept-invitation?token=` | `AcceptInvitationPage` | missing token, idle, mismatch, busy, invalid/expired, done |
| `/dashboard` | `DashboardRedirect` | first-workspace redirect, no-workspace redirect |
| `/dashboard/no-workspace` | `NoWorkspacePage` | authenticated empty state and sign-out busy state |
| `/:workspace` | `ProjectsPage` | empty with/without create capability, populated list/grid, query/no matches, all project statuses |
| `/:workspace/new` | `ConnectRepositoryPage` | GitHub unavailable, install required, repository list, filter/no matches, connecting, failure |
| `/:workspace/deployments` | `DeploymentsPage` | empty, populated, all deployment statuses/failures |
| `/:workspace/deployments/:id` | `DeploymentPage` | not found, queued/running/succeeded/failed, detected/undetected framework, static/following/polling build log |
| `/:workspace/projects/:project` | `ProjectPage` | not found plus complete capability/state matrix described below |
| `/:workspace/team` | `TeamPage` | all roles, invite success/failure, role mutation, self/non-self removal, last-owner protections |
| `/:workspace/usage` | `UsagePage` | unavailable wallet, empty period, populated resource/environment tables and price list |
| `/:workspace/billing` | `BillingPage` | no wallet, budget warning, empty/populated statement, payment states, top-up channel/amount/pending/error |
| `/:workspace/settings` | `SettingsPage` | verified/unverified account, rename allowed/read-only, rename success/failure, sign-out-everywhere confirmation |

Every `/:workspace/**` route is rendered inside `ConsoleShell`, including the unverified
email banner and capability-filtered navigation. Observer, engineer, maintainer and
owner fixtures are mandatory; hiding a control is not a substitute for exercising the
read-only layout that remains.

## Shared shell and primitive mapping

| Next source | Leptos owner | Contract to preserve |
|---|---|---|
| root `layout.tsx` | `DocumentShell` | language, title template, description, viewport, theme color and the same Archivo/Inter/JetBrains Mono font files/weights |
| `AuthShell` | `AuthShell` | dark brand room, paper form room, responsive stacking, location/footer copy and exact content widths |
| workspace `layout.tsx` | `ConsoleShell` | dark rail, light main surface, desktop sticky side layout, phone header row, email/sign-out placement and warning banner |
| `ConsolePage` | `ConsolePage` | back link, title, meta, action placement and body rhythm |
| `.btn`, variants | `Button`/`ButtonLink` | solid, ghost and text appearances; exact height, padding, type, borders, disabled, hover and focus states |
| auth/console inputs | `Field`, `PasswordField`, `SelectField` | existing label placement, underline/border treatment, autocomplete/input modes, invalid state and field error copy |
| `.plate`, `.row-list`, `.row` | `Plate`, `RowList`, `DataRow` | current borders, radii, fill, spacing and responsive wrapping |
| `DeploymentStatus`, pips | `StatusMark` | existing labels, colors and shape; never color-only meaning |
| recurring figures | `Figure` | current label/value/note type hierarchy and tabular figures |
| recurring failures | `FormProblem`/`InlineProblem` | existing copy, border/color treatment and `role="alert"` where present |

The initial port may reuse exact long utility strings to protect fidelity. A utility
sequence becomes a shared component only when the Next source already expresses the
same semantic element or the sequence repeats without page-specific visual changes.
Abstraction may not erase small intentional differences.

## Interactive component mapping

### Authentication

- `SignInForm`, `SignUpForm`, `ForgotPasswordForm`, `SetPasswordForm`, `VerifyEmail`,
  `ResendVerification`, `SignOutButton` and `SignOutEverywhere` map to Leptos actions
  with signals for the same busy, terminal and failure states.
- The sign-in `next` destination keeps the same safe-destination rule. External,
  protocol-relative and malformed destinations never become redirects.
- Button labels, disabled timing, field-level error placement and post-success routes
  are copied exactly.

### Workspace navigation

- `WorkspaceSwitcher` keeps click-outside dismissal, Escape dismissal, current marker,
  menu roles and current-workspace semantics.
- `WorkspaceNav` and `WorkspaceTabs` keep current-route detection and `aria-current`.
- Capability flags control visibility exactly as today: team uses `member.view`, usage
  and billing use `billing.view`, and settings uses `workspace.view`.

### Projects and deployment operations

- `ProjectList` preserves search, list/grid toggle, order, no-match state and both row
  and card layouts.
- `RepositoryPicker`, `DeployButton` and `RevisionList` preserve action-busy ownership,
  server failure placement and destination after success.
- `BuildLog` preserves issued-stream behavior, EventSource reconnect behavior,
  terminal fallback polling, cursor ordering, automatic bottom-following and cleanup.
- `RuntimeLog` preserves opt-in watching, minted stream URL, line ordering, scroll-to-
  bottom behavior, failure display and stream disposal.
- Fixture streams expose scripted connect, message, recoverable error, closed and
  terminal sequences under a deterministic clock.

### Project detail panels

The project page is the widest state surface and is mapped panel by panel:

| Panel | States and actions |
|---|---|
| service summary | status, active/no active revision, region, address/no address |
| sleep | blocker/explanation, reserved toggle, idle threshold, asleep duration, local/published p50/p95, no measurements, buy capability |
| domains | empty, add form, verification/certificate progress, DNS records/notes/suggestion, primary, recheck, release and retry |
| datastores | empty, add, every engine/status/size, failure, delete, restore form/history and recovery-time constraints |
| metrics | 1h/6h/24h selection, first load, refresh, unavailable, values, threshold warnings and 30-second cadence |
| revisions | empty/populated, active mark, rollback permission, busy and failure |
| recent builds | every build status, commit, trigger and failure reason |
| runtime logs | hidden without `secret.read`; otherwise all RuntimeLog states |
| environment variables | hidden without `secret.list`; reveal gated by `secret.read`, edit gated by `secret.write`, add/remove/save/version and failures |

### Team, billing and settings

- `TeamList` preserves grantable-role choices, member mutation/removal rules, invite
  form feedback and redirect when the current member loses workspace access.
- `TopUpForm` preserves suggested amounts, custom amount, payment channels, phone input,
  provider redirect, pending display, retry reload and error semantics.
- `RenameWorkspace` preserves saved feedback and refresh behavior.
- All currency remains displayed in the exact current cedi/pesewa format and all
  timestamps/durations use the same phrases and rounding.

## Landing-page mapping

The public page remains in this order: `Nav`, `Hero`, `Frameworks`, `Argument`, `Reel`,
`Rates`, `Reasons`, `Answers`, `Brief`, `Footer`.

| Section | Behavior that must be reproduced |
|---|---|
| `Nav` | dark/light mode according to the section under the bar, active anchor, document progress rule, drawer body lock, Escape close and responsive actions |
| `Hero` | exact headline wrapping, coffee stroke, CTA placement, counter and globe composition at all breakpoints |
| `Globe` | same geometry, masks, shaders, colors, camera, DPR cap, pointer response, resize, visibility pause, frame timing and disposal |
| `Frameworks` | accessible listbox/options, selected framework preview, exact marks, order and responsive composition |
| `Argument` | scroll-proportional word illumination with the same formula and completed reduced-motion state |
| `Reel` | exact deployment plates, marquee timing and reduced-motion handling |
| `Rates` | live-view-model price rows, planned items, numeric formatting and responsive ledger |
| `Reasons` | pinned scroll range, active tab calculation, progress bar, click-to-scroll, panels, mobile fallback and reduced-motion behavior |
| `Answers` | unchanged question, answer, attribution and tile ordering |
| `Brief` | person/team switch, project-shape selection, fields, pressed states and exact form layout; no new submission behavior |
| `Footer` | unchanged brand artwork, columns, signup/legal/social/meta content and responsive stacking |

Landing motion is ported from the existing numeric formulae, not approximated with a
new animation library. Rust effects register listeners/observers once and return cleanup
closures. Reduced motion is a first-class fixture and test mode.

## Styling migration without CSS source files

The present styles are translated, not reinterpreted:

| Current owner | Rust/Tailwind owner |
|---|---|
| `globals.css` `@theme` console tokens | typed Rust token table emitted into generated Tailwind input |
| `globals.css` `:root` landing tokens | the same token table under the landing namespace |
| base reset and document defaults | Rust build template emitted into the generated Tailwind input |
| component classes such as `.console`, `.btn` and `.plate` | exact Tailwind utilities in Leptos primitives/shells |
| flat `rx-*` selectors | exact Tailwind utilities in landing views; state/data variants for measured dynamic states |
| media queries | Tailwind responsive/arbitrary variants with the exact 1080, 920, 680 and 620 pixel thresholds plus height condition where used |
| keyframes and view-timeline fallbacks | Rust constants emitted into generated Tailwind input, with reduced-motion overrides |
| canvas/shader configuration | Rust constants and Three.js bindings, not CSS |

The translation workflow for each component is:

1. capture source markup, computed style, box geometry and interactive states;
2. reproduce semantic markup and accessibility attributes in Leptos;
3. translate declarations to exact utilities, using arbitrary values when the design
   does not equal a Tailwind default;
4. compare at the required viewport before refactoring repeated utilities;
5. lock the state into the browser parity suite.

No broad class-name compatibility layer is generated from the old CSS. That would hide
the migration inside generated CSS and make later ownership unclear.

## Deterministic fixture and state system

Each route accepts a development-only `scenario` selector. Scenario names are stable,
human-readable identifiers such as `projects/empty-maintainer`,
`project/domains-verifying`, `billing/payment-pending` and `auth/sign-in-invalid`.
Production release builds do not expose scenario selection.

Fixtures supply:

- a fixed current time and timezone;
- stable IDs, repository names, commit hashes, domains, money and usage values;
- explicit role/capability sets;
- fixed random/animation seeds and named animation checkpoints;
- controllable action latency and outcome;
- scripted SSE/log sequences;
- available/unavailable published price, wake and metrics data.

Reference states use three mechanisms without instrumenting Next product code:

1. reproducible server states use isolated, seeded reference databases and provider
   sandboxes already supported by the application;
2. purely client-side/transient API states use browser-harness request interception
   and scripted EventSource substitutes outside the application bundle; and
3. server/provider states that cannot be reproduced safely are compared with immutable
   screenshot, DOM-geometry and accessibility artifacts captured from the pinned Next
   revision when the state is available.

The third category is explicitly listed in the baseline manifest; it may not silently
fall back to a hand-authored expectation. The Leptos fixture for that state must match
the captured artifact. Mutable fixture state is scoped per browser/test session so
parallel runs cannot influence one another.

## Visual and behavioral verification

Required stable viewports are 1440×1000, 1280×800, 768×1024, 390×844 and 360×800 at
device-pixel ratio 1. Representative phones also run at native high DPR. Normal and
reduced-motion modes are required.

For every named scenario the harness records:

- a full-page screenshot and targeted screenshots for menus, forms, streams and long
  project panels;
- element bounding boxes, computed font properties and critical colors;
- accessible roles/names, focus order, `aria-current`, pressed/selected/expanded states
  and live/alert behavior;
- URL, scroll position, body-lock state and destination after interactions;
- browser console errors, leaked event listeners/observers where measurable, and
  unhandled promise/WASM failures.

Static pixels are exact. Font and canvas rasterization may use the migration-wide
tolerance of a maximum one-channel delta of 2/255 on at most 0.05% of pixels, only when
there is no geometry, wrapping or visible difference. A numerical threshold never
overrules visible inspection.

## Port order and gates

The UI work is sequenced to stabilize shared surfaces before complex pages:

1. a foundation spike proving Leptos SSR/hydration, Tailwind scanning of Rust class
   strings, pinned font reproduction and Three.js/WASM loading, followed by baseline
   capture, fixture schema and the comparison harness;
2. document shell, fonts, tokens and shared primitives;
3. auth shell and all unauthenticated routes;
4. console shell, workspace switcher/navigation and no-workspace route;
5. projects list, connect-repository and deployments routes;
6. project detail panels and streaming behavior;
7. team, usage, billing and settings;
8. landing static sections and responsive layout;
9. landing scroll interactions and Three.js globe;
10. complete route/state/browser matrix and manual side-by-side review.

A step may proceed when its own states pass, but it is not declared final until later
shared changes have rerun its baselines. Work may run in parallel only after the shared
primitive API and fixture view models for the affected routes are settled.

## UI-phase exit criteria

The UI phase is complete only when:

- all 18 route patterns and every state named in this document exist in Leptos;
- every required screenshot and computed-geometry comparison passes;
- interaction, keyboard, focus, accessibility and reduced-motion comparisons pass;
- the globe passes visual, lifecycle and responsive checks on supported browsers;
- fixture action/stream states work without a Next backend;
- no authored CSS, TypeScript or JavaScript exists in the new Rust application;
- a release preview builds from a clean checkout with fetched/generated assets ignored;
- the baseline manifest pins browser, Tailwind, Three.js and exact font assets, and all
  mutable fixture scenarios are isolated per test session;
- the Next.js application is still intact and runnable as the reference;
- the user completes a side-by-side review and explicitly approves UI parity.

After approval, the Next UI is frozen and removed from the active development path, but
its source and known-good image remain until the Rust backend, final cutover and rollback
window are complete. Backend work then implements production providers behind the
approved view-model contracts without redesigning the UI.

## Explicitly deferred

SeaORM entities, RLS-scoped transactions, authentication/session compatibility,
provider integrations, webhooks, real SSE issuance, live persistence, deployment
manifests, production routing and TypeScript removal outside the new UI are deferred to
the backend/repository phases. Their interfaces may be anticipated in view models, but
none is implemented as part of UI parity.
