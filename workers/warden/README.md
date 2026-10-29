# warden

Decides what may sleep, records every sleep, and measures what each wake cost.

KEDA holds the request and takes the Deployment from zero to one. This owns the policy
and the evidence. Keeping policy out of KEDA means replacing it later is a component
swap rather than an architecture change.

It observes and records. The controller remains the only thing that writes to the
cluster, because two writers would be two opinions about what should be running.

## Running it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-warden

RYOKAI_WARDEN_DATABASE_URL="postgresql://ryokai_warden:ryokai@127.0.0.1:55432/ryokai" \
  workers/target/debug/ryokai-warden
```

`RYOKAI_POLL_SECONDS` defaults to 10, `RYOKAI_REGION` to `accra-1`, and
`RYOKAI_METRICS_LISTEN` to `0.0.0.0:9106`.

## What it will not sleep

One ordered rule, in `eligibility.rs`, with a named reason for every refusal:

| Reason | Meaning |
| --- | --- |
| `not_web` | A background process. Nothing would wake it. |
| `profile_disabled` | Sleep is switched off for the environment. |
| `always_warm` | The customer bought a held replica. |
| `replica_floor` | A floor above zero, for throughput rather than warmth. |
| `eligible` | Sleeps when idle. |

The verdict is written to `environments.sleep_blocker` every pass and read by the
dashboard. Re-implementing the rule in TypeScript to show a customer why their
application stays awake would give two answers that drift apart; this way the column
is only ever an echo of the rule.

`always_warm` is named before `replica_floor` deliberately. Both mean a floor above
zero, but only one of them is something somebody paid for, and a customer who bought
warmth should be told their purchase is working rather than shown the mechanism.

## When a wake is over

**Not when a pod appears — when it can answer.** The first version closed the window on
the first sighting of a replica and recorded a 0ms cold start for a wake a visitor had
just waited seven seconds through. A wake now closes on a *ready* replica.

A pod that comes back and never passes its probe is given up on after three minutes,
timed from the pod's own birth rather than from the start of the sleep: a fortnight
asleep says nothing about how long this wake is taking. It is counted in
`ryokai_warden_unmeasured_wakes_total` and left out of the percentiles, because
publishing a wake nobody could use as a fast one would be the worst of both. That
exclusion is why `WakesNotCompleting` alerts separately — a platform whose wakes are
all failing has healthy-looking latency graphs.

Both ends of the measurement come from Kubernetes, not from a poll: `creation_timestamp`
and the Ready condition's own `last_transition_time`. Stamping either with `now()` at
the moment this loop noticed folded the reconcile interval into every published figure,
which measured the controller rather than the cold start.

## Who owns the status column

The warden. An environment at zero replicas has no ready pods, which the controller
read as `deploying` and rewrote every few seconds, flattening the `sleeping` this had
just written. The controller now returns before the status write when an environment is
allowed to sleep and has no pods at all, and this re-asserts `sleeping` on every pass.
A column with two writers who disagree is a column nobody can trust.

## The published figures

`wake_latency_stats` holds a per-framework p50, p95 and sample count, replaced whole
each pass inside one transaction. The aggregate crosses every workspace, which the
application role cannot do by design — so the aggregation happens here, where RLS is
already bypassed, and what lands in the table carries no workspace, no environment and
no customer. Anyone may read it. The marketing page and the dashboard read the same
row, because two sources for one number end with the public one being the flattering
one.

The sample count is stored because it has to be shown. A p95 over five wakes is not a
statistic.

Percentiles are nearest-rank, matching the dashboard's own helper exactly. An
interpolating percentile would report a wake latency nobody ever measured, which is a
strange thing to publish about a number whose entire appeal is that it was measured.

## Billing needs nothing from here

The meter bills replica minutes and the controller stamps a replica stopped when its
pod goes away, so an environment that sleeps stops accruing by construction. The meter
arriving at that independently is the check on this process rather than a duplicate of
it: if a sleep window and the usage ticks ever disagree, that disagreement is the
finding.

## Where a cold start's seconds go

Measured on the development cluster, with the image already on the node:

| | |
| --- | --- |
| Pod scheduled | immediately |
| Container running | ~1s |
| Ready | ~3s |

Six of the original seven seconds were the readiness probe: its first attempt came a
fraction too early and the next was five seconds behind it. A startup probe at a
one-second cadence cut the measured wake from 7000ms to 3000ms. The image pull was
never the cost, which is worth recording because it is the thing everyone assumes.
