# meter

Counts minutes and writes them down. It charges nothing.

This phase produces the numbers a wallet will later be debited against, which is the
whole point of doing it before the money: running the meter against real traffic
corrects pricing assumptions for free, and a mistake found now costs an apology rather
than a refund.

It holds no Kubernetes credentials. Compute usage is derived from the `replicas` table
the controller observes the cluster into, so the meter and the cluster are never two
sources of truth that can disagree. And it cannot rewrite a tick it has written — the
grant withholds UPDATE and DELETE, which is the property the whole billing path rests
on.

## Running it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-meter

RYOKAI_METER_DATABASE_URL="postgresql://ryokai_meter:ryokai@127.0.0.1:55432/ryokai" \
  workers/target/debug/ryokai-meter
```

| | |
| --- | --- |
| `RYOKAI_POLL_SECONDS` | How often a pass runs. Default 30. |
| `RYOKAI_METER_OVERLAP_MINUTES` | How far before the watermark a pass starts. Default 15. |
| `RYOKAI_METER_LOOKBACK_HOURS` | The furthest back a pass will ever read. Default 6. |
| `RYOKAI_METRICS_LISTEN` | Default `0.0.0.0:9104`. |

## What a pass does

Reads the newest minute already accrued, steps back a little, and asks Postgres to
generate one row per minute per running replica and per building deployment. Two
statements, both `INSERT ... SELECT ... ON CONFLICT DO NOTHING` over
`generate_series`.

Generating the minutes in the database rather than in Rust is the design, not an
optimisation. It means the unique constraint on `(subject_id, resource, minute_start)`
decides what has already been counted. A meter that worked out in memory which minutes
it had written would have to be right about its own history; this one only has to be
right about the window it asks for.

There is no cursor. The watermark is a query against the ticks, so a crash leaves
nothing to reconcile and a restart mid-hour re-reads a window it has already accrued
and writes nothing.

## The rules, and why each one is that way

**A minute is charged when a replica overlapped any part of it.** A pod alive for ten
seconds costs a minute. That is what minute resolution means; rounding the other way
would make a pod that lived entirely inside one minute free.

**A running replica's window ends at `last_seen_at`, not now.** The platform bills what
the controller observed. A controller that has stopped reconciling therefore stops the
accrual, rather than billing minutes nobody confirmed were running.

**`pending` is not charged.** It is scheduled but has no container, so no compute has
been consumed. A crash-looping pod *is* charged: it is holding the capacity it was
given, and the auto-rollback ends it within the readiness window anyway — about a
third of a pesewa at nano.

**Build minutes come from the Job's own window.** `deployments.started_at` to
`finished_at` covers the release step waiting up to five minutes on a readiness probe.
Metering that span would charge roughly fifteen pesewas a deploy for the platform
waiting, which is small and indefensible, so the builder records
`build_started_at` and `build_finished_at` and the meter counts those. A failed build
is counted too — it used the same capacity as one that worked.

**The minute in progress is not accrued.** It would be written with a whole minute's
quantity, correct under the overlap rule but a minute ahead of the clock — and the
current minute is the one number a customer would check against a clock.

**A long outage is bounded, not completed.** A meter down for a week comes back and
reads six hours, not a week. The minutes before that are lost and the lag metric says
so; taking the database down trying to be complete about them would be the worse
failure.

## Rates

From `packages/contracts`, generated into both languages. A tick records the rate
applied at accrual rather than a reference to a table, because rates change and
history must not — and because the figure shown to a customer and the figure recorded
on a tick then come from one source and cannot disagree.

Amounts are **micropesewas**, a millionth of a pesewa. A nano process minute costs
0.069 pesewas, so an integer-pesewa rate at minute resolution would round every tick
to zero and meter nothing. The wallet stays in integer pesewas; the rounding happens
once, when accrued usage is settled into a debit.

Four of the ten published rates are `metered: false` — volumes, managed databases,
egress and reserved capacity. They are published because the pre-deploy disclosure has
to state what keeps charging while an environment sleeps, and the flag is per rate so a
price list can be shown without implying the line is being counted.

## What to watch

`ryokai_meter_accrual_lag_seconds` is the one that matters. A meter which is up,
connected and accruing nothing looks healthy by every other measure, and the minutes it
misses are unrecoverable once they fall outside the lookback — so the alert watches the
lag rather than the process.
