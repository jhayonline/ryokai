# releaser

Turns "an image exists" into "this is what production should be", and takes it back
when the image will not run.

It holds no Kubernetes credentials. Everything it does is a write to Postgres, and the
controller is what notices. That is the whole reason it is a separate process from
both of its neighbours:

- the **builder** must not be able to create a revision, or a compromised builder puts
  an arbitrary image into production;
- the **controller** must not either, or a bug in it can lose the rollback target an
  incident depends on.

So the step between them is a third narrow grant: insert a revision, point an
environment at one, update a deployment's outcome. No DELETE anywhere, no UPDATE on a
revision, and column-scoped writes — it cannot rename an environment, move its region
or change the branch it deploys.

## Running it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-releaser

RYOKAI_RELEASER_DATABASE_URL="postgresql://ryokai_releaser:ryokai@127.0.0.1:55432/ryokai" \
RYOKAI_REGION=accra-1 \
RYOKAI_READINESS_SECONDS=300 \
  workers/target/debug/ryokai-releaser
```

## What a pass does

**Promote.** For each deployment the builder left in `releasing` with an artifact and a
runtime profile: work out the next revision number for that environment, find its
current secret bundle, create the revision, and point the environment at it. One
transaction — an environment aimed at a revision that does not exist is a state
somebody has to be talked through repairing.

The secrets bound in are the environment's *current* set, not the set that existed
when the build started. A deploy is meant to pick up a variable changed while it ran.

**Confirm, or roll back.** For each promoted deployment: if the controller reports the
environment running *and* the environment still points at this revision, the deployment
is live. If the environment has moved on, the deployment is marked superseded —
rolling anything back on its behalf would undo somebody's newer decision. Otherwise,
once the readiness deadline passes, the environment goes back to its previous revision
and the deployment fails with what Kubernetes actually said.

## Why the readiness check needs both halves

A zero-downtime rollout keeps the previous revision's pods serving until the new one is
ready. "Some pod in this namespace is ready" is therefore true throughout a deploy that
is failing — and building this found exactly that bug: a revision whose image could not
be pulled was marked live, because the old revision's pod was still answering.

The controller now counts readiness for the active revision only, and this process
checks the environment both reports running *and* still points here.

## Rolling back

Two paths, same mechanism:

- **automatic**, when a promoted revision does not become ready within
  `RYOKAI_READINESS_SECONDS` (five minutes by default, because a cold image pull plus a
  framework boot is not fast and rolling back a deploy that was about to work is worse
  than waiting);
- **by hand**, from the dashboard, which runs no build at all.

Neither needs a builder to be free or the repository to still contain the commit, which
is the reason revisions are immutable and kept.
