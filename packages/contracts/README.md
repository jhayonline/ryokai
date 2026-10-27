# @ryokai/contracts

The single source of truth for the shape of Ryokai's domain.

`src/domain.ts` describes every entity the API, the dashboard and the Rust workers
exchange. Everything else is generated from it:

| Generated file | Consumer |
| --- | --- |
| `src/generated/domain.ts` | Next.js — the API and the dashboard |
| `workers/shared/src/generated/domain.rs` | the Rust workers |
| `db/SCHEMA.md` | whoever writes the next migration |

```sh
bun run generate         # regenerate all three
bun run generate:check   # fail if any is out of sync — this is what CI runs
```

## Why generate rather than hand-maintain

The API and the workers both read and write the same tables in two languages. Kept by
hand, those type definitions drift, and the drift does not surface as a compile error
in either language — it surfaces as a production bug in the metering or billing path,
weeks later, in whichever service was not updated. Generating both from one description
makes that class of bug impossible to introduce without CI failing.

## Conventions the generators enforce

**One wire format.** JSON keys are camelCase in both directions. TypeScript interfaces
use camelCase fields; Rust structs use snake_case fields with
`#[serde(rename_all = "camelCase")]`; the database uses snake_case columns. Three
spellings of one contract, all derived, none typed twice.

**`bigint` is a string on the wire.** A pesewa amount fits in a JavaScript number
today, but money must not acquire a precision bug later, and byte counters will exceed
2^53. Rust serialises `i64` through a helper so both sides agree.

**`bytes` is base64 on the wire,** spelled `string` in both languages. Whoever needs
the raw bytes decodes them deliberately.

**Credentials are not in the contract.** A password hash, a refresh token hash and an
encryption key live in the database and never cross the API boundary, so they have no
place in a file whose purpose is describing what does.

## Adding to the contract

Entities are added in the phase that first needs them, so this file describes what the
platform actually stores rather than tables nobody writes to yet. After editing
`src/domain.ts`: run `bun run generate`, write the migration that matches `db/SCHEMA.md`,
and commit the generated output alongside the change.
