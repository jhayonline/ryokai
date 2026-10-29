# steward

Provisions managed datastores, records their backups, and drives restores.

A separate component from the controller rather than more work inside it, because the
two hold different and unusually dangerous credentials. The controller holds the
Kubernetes API; this additionally holds superuser on the cluster storing every
customer's data. Merging them would put a bug in revision reconciliation behind the
credential that can read every tenant database.

## Running it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-steward

RYOKAI_STEWARD_DATABASE_URL="postgresql://ryokai_steward:ryokai@127.0.0.1:55432/ryokai" \
RYOKAI_TENANT_ADMIN_URL="postgresql://postgres:$PASSWORD@127.0.0.1:55433/postgres" \
RYOKAI_CACHE_ADMIN_URL="redis://ryokai-admin:ryokai-cache-admin@127.0.0.1:56380" \
  workers/target/debug/ryokai-steward
```

The two administrative credentials come from Kubernetes Secrets the operator and the
manifests create — `tenant-shared-superuser` and `tenant-cache-admin`, both in
`ryokai-data`. In development the clusters are reached through a port-forward, so the
hosts above are local; in the cluster they are the Services directly.

`RYOKAI_POLL_SECONDS` defaults to 15, `RYOKAI_REGION` to `accra-1`,
`RYOKAI_DATA_NAMESPACE` to `ryokai-data`, `RYOKAI_SHARED_CLUSTER` to `tenant-shared`,
`RYOKAI_RECOVERY_STORAGE` to `4Gi` and `RYOKAI_METRICS_LISTEN` to `0.0.0.0:9107`.

## What it writes, and where

Two Kubernetes objects per datastore and nothing else: the connection Secret in the
environment's own namespace, and the policy in the data namespace admitting that
environment. The controller owns everything else in a tenant namespace.

Ownership is split by object rather than by namespace, which is the only split that
keeps two writers from overwriting one another. These two are the steward's because
they are the two it alone knows the contents of — it generated the password, and it
decided which cluster the database landed on.

In Postgres it holds almost nothing: it may say where a datastore lives and whether it
is ready, record backups and finish restores. It cannot create a datastore, because
one nobody asked for should not be able to appear. It cannot delete one, because that
row is the only record that what is sitting in object storage belongs to somebody. It
cannot rename one, because the name is the variable an application reads its
connection string from.

## Isolation, by engine

**PostgreSQL** gets a database and a role per datastore on a shared cluster. Almost
all of the work is what gets taken away: a fresh database grants CONNECT to PUBLIC, so
without the revoke every customer could open every other customer's. The cluster's own
`tenancy`, `postgres` and `template1` are closed in `postInitSQL` for the same reason —
from inside any of them a tenant can read `pg_database` and enumerate everybody.

**Valkey** has no equivalent of a database, so the wall is an ACL user confined to a
key prefix. `~prefix:*` and `&prefix:*` cover keys and channels; `-@dangerous` takes
away the commands whose blast radius is the instance rather than the caller.
`FLUSHALL` on a shared cache is every customer's data.

That prefix is a real constraint on the customer and the platform says so: it arrives
as its own variable next to the connection string, because a client library takes a
prefix as configuration and burying it in a URL would hand somebody a cache whose
every command fails for reasons they cannot see.

Both are checked from inside a tenant pod rather than argued about. A database role
opens its own database and is refused by name on all three of the cluster's; a cache
user writes inside its prefix, gets `NOPERM` outside it, and is refused `FLUSHALL`.

## Passwords

Generated here, written into the cluster once, and never stored anywhere this platform
can read back. The role is created with one and the environment's Secret gets it in
the same pass — nothing lands in Postgres, so there is no column whose exposure would
hand somebody every customer's database.

A lost password can therefore only be replaced, not recovered. That is the right
trade: rotating is something the platform can do at any time, and a recoverable
credential store is a thing that gets stolen.

The Valkey user is re-asserted every pass, with the password read back from the
Kubernetes Secret. ACL users set at runtime are lost when the server restarts, and a
cache that forgets its users is a fleet of applications that cannot authenticate.

## Restores

CloudNativePG recovers a *cluster* from its object store, not a database. Recovering
one customer's database out of a shared cluster therefore means standing up a second
copy of that whole cluster at the chosen moment, taking the one database out of it,
and loading that into a fresh datastore on the live one.

Expensive, and the alternatives are worse. Restoring the shared cluster in place would
roll every other customer back to a moment they did not choose; keeping per-database
dumps instead of WAL would turn "any second this week" into "whenever the dump ran".

It always lands in a different datastore, which a check constraint enforces. A restore
to a misjudged moment is only recoverable while the original is still there, so the
customer ends up with both and decides which to keep — and the original is left
exactly as it was, damage included.

Two details that would each have been a quiet disaster:

- The recovered cluster carries **no backup stanza**. One would archive WAL into the
  same object store path as the cluster it was recovered from and corrupt the archive
  the original depends on.
- The recovery target is sent as **RFC 3339 with an explicit offset**. A naive
  timestamp is read in the server's timezone, and a target an hour out is a restore
  that silently includes the thing it was meant to go back before.

Each restore advances one step per pass rather than being awaited. A cluster recovery
takes minutes, and a steward sitting inside one is a steward not provisioning anybody
else's database.

## Things that are written repeatedly on purpose

The admission policy and the Valkey ACL are re-asserted on every pass, not written
once. A policy written once is a policy that was right once: widening it to cover the
cache's port left every database created before that change admitted on the old rule,
with nothing to notice or correct it.

Backups are re-walked every pass too, deduplicated by a unique index rather than by a
high-water mark of the steward's own, so a steward that was down overnight still picks
up the backup taken while it was.

## What a failure does

Nothing is cleaned up. A half-made database may hold the only copy of something, and a
steward that tidied up after itself would be one that deletes data on a transient
error.

A datastore that never reached `available` is retried, because it holds nothing and
the usual cause is the cluster being briefly unreachable. One that was available and
later failed is left alone: there is data behind it, and a retry would be this process
guessing at what went wrong underneath a customer's database.
