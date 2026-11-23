# Ryokai

Ryokai is a Ghana-focused application hosting platform: connect a repository,
deploy it close to African users, and pay for the compute that actually runs.

The stack is Rust across the application boundary. Leptos renders and hydrates the
web interface, Loco owns the HTTP/backend foundation, SeaORM owns database access and
migrations, and the infrastructure workers are separate Rust processes. Generated
WASM glue and third-party browser assets are build output rather than authored
JavaScript source.

- [Architecture](./docs/ARCHITECTURE.md) — domain model, topology, isolation, deploy
  path, billing, and security.
- [Roadmap](./docs/ROADMAP.md) — the phased implementation order.
- [Database schema](./db/SCHEMA.md) — the generated column reference.
- [Payments](./docs/PAYMENTS.md) — wallet and payment-provider design.

## Current status

The Rust foundation is in place:

- the existing Leptos UI is hosted by one Loco/Axum server;
- browser routes render through Leptos while `/api/**` retains an API-safe JSON
  boundary;
- Loco provides the application boot path, health endpoint, Redis queue connection,
  mailer and job infrastructure;
- the forward-only PostgreSQL history is implemented as SeaORM migrations; and
- the existing Rust infrastructure workers remain in their own workspace.

Identity is real. A visitor can sign up, verify their email, sign in and out, and
reset a password (which signs out every other session), through both the Leptos
pages and the JSON `/api/auth/**` API. Sessions use short-lived access tokens and
rotating refresh tokens with reuse detection; auth endpoints are rate-limited in
Valkey; account changes are audit-logged in the same transaction. The web process
connects as the non-owner `ryokai_app` role, and every tenant read and write goes
through a transaction-local row-level security scope, which the test suite proves
by running as that role.

Workspaces and teams are real too. A user can create and switch between
workspaces, rename one, invite people by email (an existing account joins at once;
a new address gets a week-long link to set a password, and holds nothing until it
is used), change roles, remove members or leave. Nobody can grant or remove
authority above their own role, and a workspace never loses its last owner, even
under concurrent changes. Every change is in the workspace's audit log page, and
the overview lists the workspace's real projects. All of it is available through
the console pages and the JSON `/api/workspaces/**` API.

This completes phase 1 of the [roadmap](./docs/ROADMAP.md).

Repositories connect through a GitHub App. A workspace connects an installation
(checked with GitHub, so nobody can attach someone else's), picks a repository, and
gets a project with a production environment and a queued first deployment for the
`forge` worker to build. Pushes and pull requests arrive through a signed webhook
and are recorded for `forge`, which clones private repositories with a short-lived,
read-only token for that one repository.

Deploying is real. A project page shows a picture of the live site (taken by the
`lens` worker through a credential-less headless browser), its address with a copy
button, its revisions with one-click rollback that rebuilds nothing, and its recent
builds. Deploy records the branch's head commit, cancels a build still in flight,
and queues a new one. The deployment list and each deployment's page show the stage
it has reached, the reason in plain words when it failed, and the build log, live
through `relay` while it runs.

Project settings are real too: the branch and folder a project builds, and its
environment variables. Variables are encrypted with the same key `conductor` uses
to hand them to the running site, written as a new version on every change (so a
rollback restores the variables a revision shipped with), listed by name, and
revealed one at a time with an audit entry. Usage and billing still show fixtures;
they wait on metering.

## Running locally

The repository pins Rust 1.94 in `rust-toolchain.toml`. You also need Docker,
`cargo-leptos` 0.3.11, the `wasm32-unknown-unknown` target, and the pinned Tailwind
standalone CLI used by cargo-leptos.

```sh
cp .env.example .env
docker compose -f deploy/local/compose.yaml up -d

export DATABASE_URL_OWNER=postgres://ryokai:ryokai@127.0.0.1:55432/ryokai
cargo run -p ryokai-migration -- up
cargo run -p ryokai-migration -- status

# The server reads its settings from the environment, not from .env, so load it
# into the shell first
set -a; source .env; set +a

# Loco's normal server command
cargo loco start

# Leptos development server with Tailwind, SSR rebuilds, and hydration reloads
cargo leptos watch -p ryokai-web-ui
```

The local compose stack exposes PostgreSQL on `55432` and Valkey on `56379` so it
does not collide with default system services. The values in `.env.example` match
those ports. `MAIL_TRANSPORT=log` keeps development email local and prints its links
to the terminal; without it the development mailer discards messages. Leave the
signing secrets commented out locally: an empty value overrides the development
default and the server fails to start.

### Deploying for real locally

Deploy in the browser queues a build; four workers take it from there. They run on
this machine against the local cluster and the compose database:

```sh
deploy/cluster/toolchain.sh        # kubectl, k3d and helm into .bin
deploy/cluster/cluster.sh up       # the cluster; downloads about 1.5GB the first time
deploy/local/workers.sh roles      # local passwords for the workers' database roles
deploy/local/workers.sh builder    # the Paketo Noble builder into the cluster, about 1.45GB once
deploy/local/workers.sh run        # forge, releaser, conductor and relay; Ctrl-C stops them
```

`forge` reads `GITHUB_APP_ID` and the private key from `.env` to build private
repositories. `relay` serves the live build log on `localhost:8081`, matching
`RELAY_ORIGIN`.

### Connecting GitHub locally

Without GitHub settings the app runs and the New project page says GitHub is not set
up. To connect real repositories, register a GitHub App of your own for development:

1. On GitHub, open **Settings → Developer settings → GitHub Apps → New GitHub App**.
2. Name it something unique, such as `ryokai-dev-<you>`. Homepage URL:
   `http://localhost:3001`.
3. **Callback URL:** `http://localhost:3001/dashboard/github/setup`, and tick
   **Request user authorization (OAuth) during installation**. Ryokai uses that
   authorization to confirm, with GitHub, that the person connecting an installation
   can actually see it. GitHub then disables the separate Setup URL; that is expected.
4. **Webhook:** active. GitHub cannot reach `localhost`, so create a channel at
   <https://smee.io> and use its URL here. Set a **webhook secret** (any long random
   string) and keep it.
5. **Repository permissions:** Contents, read-only; Metadata, read-only; Pull
   requests, read-only. **Subscribe to events:** Push, Pull request.
6. **Where can this GitHub App be installed:** only on this account.
7. Create the app. On its page, note the **App ID**, **generate a client secret**,
   and under **Credentials → Key pairs**, **generate a private key** (a `.pem` file
   downloads).

Then set these in `.env` and load it again:

```sh
GITHUB_APP_ID="123456"
GITHUB_APP_PRIVATE_KEY_PATH="/path/to/ryokai-dev-you.private-key.pem"
GITHUB_WEBHOOK_SECRET="the secret from step 4"
GITHUB_CLIENT_ID="Iv1..."
GITHUB_CLIENT_SECRET="the secret from step 7"
```

Ryokai asks GitHub which app that ID belongs to and builds the install link from
GitHub's answer. `GITHUB_APP_SLUG` is optional; if you set it and it disagrees, no
install link is offered and the server log says why, rather than sending people to
install somebody else's app.

Forward the webhooks to the dev server in another terminal:

```sh
npx smee-client --url https://smee.io/<your-channel> \
  --target http://localhost:3001/api/webhooks/github
```

Pushes then appear in the `git_events` table. Turning them into builds is `forge`'s
job; see `workers/forge/README.md`. Until `forge` mints installation tokens for
cloning, it builds public repositories only.

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p ryokai-migration
cargo test -p ryokai-web-ui
cargo check -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo leptos build -p ryokai-web-ui

cargo fmt --manifest-path workers/Cargo.toml --all -- --check
cargo clippy --manifest-path workers/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path workers/Cargo.toml --all
```

CI runs independent format/lint, migration, web, and worker jobs. It also rejects
tracked JavaScript/TypeScript sources and retired Node package manifests. The cluster
suite stays separate because it creates a Kubernetes cluster and validates the
infrastructure path end to end:

```sh
deploy/cluster/toolchain.sh
deploy/cluster/cluster.sh up
```

See [deploy/cluster/README.md](./deploy/cluster/README.md) for the cluster workflow.

## Layout

```text
apps/web/          Loco backend foundation and Leptos UI
workers/           Rust workspace for infrastructure workers and shared types
db/migration/      Forward-only SeaORM migrations and PostgreSQL extensions
db/SCHEMA.md       Generated schema reference
deploy/            Local services and cluster manifests/tooling
docs/              Architecture, roadmap, and implementation plans
```

The workers are intentionally isolated from the web process. Forge builds images,
releaser binds images to environments, conductor reconciles the cluster, relay moves
logs, meter records usage, and treasury owns wallet settlement. Their database roles
remain narrow so no single process can both build an image and put it into production.
