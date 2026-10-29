# treasury

The only component that may move money.

It settles accrued usage into debits, credits payments a verified webhook confirmed,
enforces the spending limit, and suspends a workspace whose balance has run out — then
starts it again when the balance comes back.

Enforcement lives here rather than in the API because it has to happen whether or not
anyone is logged in. A wallet runs dry at three in the morning just as easily as at
noon.

It holds no Kubernetes credentials and no payment credentials. Everything it does is a
write to Postgres; the controller follows, and the provider is only ever spoken to by
the web tier.

## Running it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-treasury

RYOKAI_TREASURY_DATABASE_URL="postgresql://ryokai_treasury:ryokai@127.0.0.1:55432/ryokai" \
  workers/target/debug/ryokai-treasury
```

`RYOKAI_POLL_SECONDS` defaults to 20; `RYOKAI_METRICS_LISTEN` to `0.0.0.0:9105`.

## The invariant

**A wallet's balance equals the sum of its ledger.** The balance column is a cached
rollup for reading; the ledger is the authority. Every statement that moves money
locks the wallet row and writes the entry and the balance in one transaction, which is
what makes that a property rather than a hope.

Reconciliation recomputes every balance from its ledger each pass and reports what
disagrees — without correcting it. A balance that has parted company with its history
is a question for a person, and rewriting one to match the other would destroy the
evidence of which was wrong. `ryokai_treasury_drifted_wallets` must be zero; the alert
on it is the one that should never fire.

The treasury can append to the ledger and can never edit or delete it. An authority
its own writer can rewrite is not one.

## The carry

Usage accrues in micropesewas and the ledger is in whole pesewas, so every settlement
has a remainder. It is carried, not rounded.

A nano process minute costs 0.069 pesewas. Rounding each settlement to a whole pesewa
would move money on every pass, in the same direction every time — over a month of
minute-resolution settlements that is not a rounding error but a policy nobody chose.
Carrying means settling every minute separately and settling ten hours at once reach
exactly the same total, which is what the test in `money.rs` asserts.

Both the carry and the settlement cursor live on the wallet, and both are read under
the row lock. Nothing holds a copy of either: a stale carry is a wrong bill.

## What a pass does

**Payments first.** A customer who has just topped up to get their application back
should not wait a whole cycle. Each delivery is matched to a top-up by the provider's
reference; a delivery for a payment we never started, one whose amount disagrees with
what was asked for, and one the provider says failed are all recorded with distinct
outcomes rather than being dropped — "they say they paid and nothing happened" has to
be answerable.

A retried delivery credits nothing. Two guards: the treasury checks the status, and a
unique index on `top_up_id` makes a second credit impossible even under a race.

**Then settlement.** Only whole elapsed minutes, because the meter does not write the
minute in progress and billing for one it has not counted would put the ledger ahead
of the usage it summarises.

**Then enforcement.** The customer is warned before anything stops — at their own
threshold, or when the burn rate implies two days left, whichever comes first. The
warning says storage keeps charging while asleep, because a customer who read "idle
costs nothing" and then ran dry needs to have been told why beforehand.

At zero, or at a spending limit whose declared action is to stop: compute goes to
zero and the environment is marked suspended. **Volumes, databases, images, secrets
and configuration are retained.** The grant is scoped to the status column precisely
so that a bug here cannot become data loss. Never delete a customer's data on a first
payment lapse — mobile money balances run dry for ordinary reasons, and instant
deletion turns a recoverable support conversation into a permanent loss of a customer.

A top-up resumes everything, because it was all still there.

## Notifications

The treasury decides; it does not send. It appends to an outbox and
`scripts/send-notifications.ts` drains it under its own narrow role. Keeping the
decision and the delivery apart means this process needs no mail credentials and no
egress, and a notice that was decided but never delivered is a row somebody can look
at rather than a log line about an exception.
