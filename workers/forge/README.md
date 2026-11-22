# forge

Turns a repository into a digest-pinned image.

It claims a queued deployment, shallow-clones the repository, works out how it builds,
runs the build as a Kubernetes Job, copies the log into Postgres with secrets removed,
and records the artifact.

It stops there. It holds no grant to write a revision, so a build can never put an
image into production by itself — that is the releaser's job, and the separation is
enforced by the database rather than by convention.

## Running it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-forge

RYOKAI_FORGE_DATABASE_URL="postgresql://ryokai_forge:ryokai@127.0.0.1:55432/ryokai" \
RYOKAI_REGION=accra-1 \
RYOKAI_BUILDER_IMAGE="ryokai-registry:5000/paketo/builder:jammy-full" \
RYOKAI_REGISTRY_PUSH_HOST="ryokai-registry:5000" \
RYOKAI_REGISTRY_API="http://localhost:5050" \
RYOKAI_INSECURE_REGISTRIES="ryokai-registry:5000" \
GITHUB_APP_ID=... GITHUB_APP_PRIVATE_KEY_PATH=~/path/to/app.private-key.pem \
  workers/target/debug/ryokai-forge
```

With `GITHUB_APP_ID` and the key (`GITHUB_APP_PRIVATE_KEY` as PEM text, or
`GITHUB_APP_PRIVATE_KEY_PATH`), forge reads private repositories: for each build it
asks the Ryokai GitHub App for a token that can read that one repository, for an hour
at most. The token reaches git as a header setting, never in the clone URL, because
git saves the URL into the checkout's `.git/config` and the build, which runs the
customer's code, reads the checkout. Without the app, only public repositories build.

To check against real GitHub (it clones the repository, then checks that it cannot
without the token):

```sh
FORGE_LIVE_INSTALLATION=<installation id> FORGE_LIVE_REPOSITORY=owner/name FORGE_LIVE_BRANCH=main \
  cargo test --manifest-path workers/Cargo.toml -p ryokai-forge live
```

The builder image has to be reachable from inside the cluster. Locally, push it into
the k3d registry once — a local transfer, rather than a 6GB pull inside containerd:

```sh
docker pull paketobuildpacks/builder-jammy-full:latest
docker tag paketobuildpacks/builder-jammy-full:latest localhost:5050/paketo/builder:jammy-full
docker push localhost:5050/paketo/builder:jammy-full
```

`RYOKAI_REGISTRY_PUSH_HOST` and `RYOKAI_REGISTRY_API` differ on purpose: the build Job
pushes to the registry as the cluster sees it, and this process asks for the digest as
the host sees it. They are the same value only when forge runs in-cluster.

## How a build runs

One Job, three containers in sequence, no Docker daemon anywhere:

| Step | What it does |
| --- | --- |
| `fetch` | Shallow, single-branch clone. Separate so "we could not reach your repository" is distinguishable from "your code did not compile" |
| `configure` | Writes detection's `BP_*` variables into `/platform/env` |
| `build` | `/cnb/lifecycle/creator` — detects, builds and pushes in one pass |

The Job is written as a sandbox first: no Kubernetes API token, no inbound traffic, all
capabilities dropped, a hard deadline, bounded resources, and no retry. A build runs
the customer's own code, so it gets the same care as a tenant workload.

## Three things that are not obvious

**Buildpack configuration goes in `/platform/env/<NAME>` files, not container
environment variables.** Only the lifecycle itself reads the process environment. Set
`BP_WEB_SERVER` as an env var and a static site gets as far as `nginx provides unused
nginx`, then `No buildpack groups passed detection` — which reads like a missing
buildpack rather than configuration that never arrived.

**`fsGroup` must be set on the pod.** Without it the emptyDir volumes are owned by
root, and the lifecycle — which is not root — cannot write a single layer.

**The clone URL is an argv entry, never shell text.** For a private repository it
carries a short-lived installation token, and a token on a command line is readable by
anyone who can describe the pod.

## Detection

`src/detect.rs`. The order in `detect()` is the contract, not a pile of heuristics: a
Next.js app that also has a Dockerfile builds from the Dockerfile, and a Laravel app
that also has a package.json is still Laravel. Nothing is executed — it reads file
names and parses a few known files, and every line of customer code runs inside the
Job.

Detection can also *block*, when the build is already known to fail. A PHP project
without a committed `composer.lock` is the case that exists today: left to run it
spends two minutes to reach a stack trace from inside composer's phar, and blocked it
takes ten seconds to reach one sentence naming the command to run.

## What is verified, and what is not

Built end to end against real public repositories:

| Framework | Repository | Result |
| --- | --- | --- |
| Static (nginx) | `paketo-buildpacks/samples`, `web-servers/nginx-sample` | builds, digest recorded |
| Node | `paketo-buildpacks/samples`, `nodejs/npm` | builds, digest recorded |
| Django | `heroku/python-getting-started` | detected correctly; the build fails because the repository pins Python 3.15, which this builder image does not have |
| Laravel | `laravel/laravel` | detected correctly; blocked because the Laravel skeleton does not commit `composer.lock` |

Both failures are the repository being ahead of the builder rather than the platform
being wrong, and both now report that clearly. Dockerfile builds are detected and
refused with a message saying so; BuildKit has not been wired up yet.
