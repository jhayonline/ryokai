# relay

Streams logs. The build log out of Postgres, the running application out of the
Kubernetes API, both as server-sent events.

It is a separate process from the dashboard for one reason: a log stream is a
long-lived connection, and a request that stays open for an hour does not belong in
the same pool as a request that renders a page. Hundreds of open streams should not be
able to starve someone's sign-in.

It is also the only Ryokai component that reads pod logs, so it is the only one that
needs that grant — and it holds nothing else. No writes, anywhere, to either
Postgres or Kubernetes.

## Running it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-relay

RYOKAI_RELAY_DATABASE_URL="postgresql://ryokai_relay:ryokai@127.0.0.1:55432/ryokai" \
TOKEN_SIGNING_KEY="$(grep -oP '(?<=^TOKEN_SIGNING_KEY=).*' .env | tr -d '"')" \
APP_ORIGIN=http://localhost:3000 \
  workers/target/debug/ryokai-relay
```

`RYOKAI_RELAY_LISTEN` defaults to `0.0.0.0:8081`.

## Endpoints

| | |
| --- | --- |
| `GET /healthz` | Process is up |
| `GET /readyz` | Database is reachable |
| `GET /v1/builds/{deploymentId}/log?token=…` | The build log, from its beginning, then live |
| `GET /v1/environments/{environmentId}/log?token=…` | The running application, across every pod of the active revision |

## Why the token is in the query string

Because `EventSource` cannot set a header. That is the whole reason, and it is worth
saying plainly rather than leaving it to look like carelessness.

What follows from it:

- the token is **scoped to one stream** — it names a kind and an id, and a token minted
  for one environment's logs will not open another's, so a leaked URL leaks one
  environment's logs and not an account;
- it is **short-lived**, minted by the API per request after it has checked membership
  and capability — the relay re-derives nothing about who you are;
- the signature is **verified before the payload is parsed**, so a forged token is
  rejected without its contents ever being interpreted;
- every refusal is the **same 403** with the same body. Whether the token was expired,
  forged, or for a different environment is not something an unauthenticated caller
  should be able to tell apart.

## What it does not do

It does not decide what you may see. The API does that, and the token is the
decision — the relay only checks that the decision is genuine and applies to the
stream being asked for. Putting the authorization here as well would mean two
implementations of the same rules, and the one nobody looks at would be the one that
is wrong.

It does not retain anything either. The durable copy of a running application's logs
is written by the collector in `deploy/cluster/manifests/71-logs.yaml`, straight to
object storage, redacted on the way. This process is for watching, not for keeping.
