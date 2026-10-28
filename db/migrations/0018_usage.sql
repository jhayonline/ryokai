-- Metering: one row per minute of one billable resource.
--
-- Append-only, and idempotent by construction. The meter reads a window of replica
-- and build lifetimes and writes a tick per whole minute; the unique constraint on
-- (subject_id, resource, minute_start) means a meter that restarts mid-hour and
-- re-reads a minute it already accrued writes nothing. That is the only idempotency
-- property that matters in a billing path, so it is a constraint rather than a
-- convention — an `ON CONFLICT DO NOTHING` that the database enforces.
--
-- Nothing is charged yet. This phase produces numbers; the wallet and the ledger come
-- next, and running the meter against real traffic before any money moves is how
-- pricing assumptions get corrected for free.

CREATE TYPE billable_resource AS ENUM (
    'process_compute',
    'persistent_volume',
    'managed_database',
    'egress_bandwidth',
    'build_minutes',
    'reserved_capacity'
);

CREATE TYPE usage_subject AS ENUM (
    'replica',
    'deployment',
    'volume',
    'datastore',
    'environment'
);

CREATE TABLE usage_ticks (
    id                  uuid              PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id        uuid              NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,

    -- The subject is a replica for compute and a deployment for a build, not an
    -- environment. Two replicas of different sizes running in the same minute are two
    -- ticks; keying uniqueness on the environment would have collapsed them into one
    -- and under-billed by however many replicas were running.
    subject_kind        usage_subject     NOT NULL,
    subject_id          uuid              NOT NULL,

    -- Denormalised. Every dashboard query groups by environment, and reaching it from
    -- a replica means joining through revisions and environments — making the one
    -- query a customer waits on the slowest one in the system.
    environment_id      uuid,

    resource            billable_resource NOT NULL,

    -- Half-open: this tick covers [minute_start, minute_start + 1 minute).
    minute_start        timestamptz       NOT NULL,

    quantity            bigint            NOT NULL,

    -- Copied from the rate, so a tick can be read without the price list that
    -- produced it. A row that cannot be explained on its own is a row somebody will
    -- eventually have to explain to a customer.
    unit                text              NOT NULL,

    -- Captured at accrual, never referenced. Rates change; history must not.
    rate_micropesewas   bigint            NOT NULL,
    amount_micropesewas bigint            NOT NULL,

    shape               text,
    created_at          timestamptz       NOT NULL DEFAULT now(),

    -- What makes a restart safe.
    CONSTRAINT usage_ticks_subject_minute_key UNIQUE (subject_id, resource, minute_start),

    -- A minute that is not a minute would break the uniqueness above without
    -- tripping it: two ticks a few seconds apart would both be accepted and the
    -- same minute would be billed twice.
    CONSTRAINT usage_ticks_minute_truncated
        CHECK (minute_start = date_trunc('minute', minute_start)),

    CONSTRAINT usage_ticks_quantity_positive CHECK (quantity > 0),
    CONSTRAINT usage_ticks_rate_non_negative CHECK (rate_micropesewas >= 0),

    -- The arithmetic, enforced. A meter bug that writes an amount disagreeing with
    -- its own quantity and rate cannot be committed, which is worth more here than
    -- anywhere else in the schema: nobody reviews a number that looks plausible.
    CONSTRAINT usage_ticks_amount_matches
        CHECK (amount_micropesewas = quantity * rate_micropesewas),

    CONSTRAINT usage_ticks_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE
);

COMMENT ON TABLE usage_ticks IS
    'One minute of one billable resource, append-only. Unique on (subject_id, resource, minute_start) so a restarted meter cannot double-bill. Amounts are micropesewas: a nano process minute costs 0.069 pesewas, which integer pesewas cannot represent.';

-- The dashboard's two questions: what has this workspace used this month, and what
-- has this environment used. Both are a range scan over minute_start.
CREATE INDEX usage_ticks_workspace_minute_idx
    ON usage_ticks (workspace_id, minute_start DESC);

CREATE INDEX usage_ticks_environment_minute_idx
    ON usage_ticks (environment_id, minute_start DESC)
    WHERE environment_id IS NOT NULL;

-- How the meter finds where it left off without scanning the table.
CREATE INDEX usage_ticks_resource_minute_idx
    ON usage_ticks (resource, minute_start DESC);

ALTER TABLE usage_ticks ENABLE ROW LEVEL SECURITY;

CREATE POLICY usage_ticks_in_scope ON usage_ticks
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

-- Read-only to the application. A customer sees what they used; nothing that serves a
-- request can write a billing record, so a compromised web tier can neither invent
-- usage nor erase it. Correcting a mistaken tick means an adjustment in the ledger,
-- which is the path that leaves a trace.
--
-- Written as a REVOKE, not a GRANT. 0001 gives the application role SELECT, INSERT,
-- UPDATE and DELETE on every table created from then on, so `GRANT SELECT` here would
-- have changed nothing while reading exactly as though it had restricted something —
-- the most dangerous shape a line of SQL can take.
REVOKE INSERT, UPDATE, DELETE ON usage_ticks FROM ryokai_app;
