-- Scale-to-zero: the record of every sleep, and how long the wake took.
--
-- The mechanism belongs to KEDA and the policy to `warden`, but the evidence lives
-- here. Every wake writes its measured latency, because the first request after idle
-- is the single number this feature will be judged on, and "roughly a second or two"
-- is not an answer to a customer who timed it.
--
-- Compute accounting needs nothing new. The meter bills replica minutes and the
-- controller stamps a replica stopped when its pod goes away, so an environment that
-- scales to zero stops accruing by construction rather than by a second mechanism
-- that could disagree with the first.

CREATE TYPE wake_trigger AS ENUM ('request', 'deploy', 'manual', 'resumed');

CREATE TYPE sleep_blocker AS ENUM (
    'eligible',
    'not_web',
    'replica_floor',
    'always_warm',
    'profile_disabled'
);

-- --- when a pod became ready ---------------------------------------------------

ALTER TABLE replicas
    -- The far end of a wake measurement. Set once, by the controller, the first time
    -- a pod passes its probe — never moved afterwards, so a restart hours later does
    -- not rewrite how long the original wake took.
    ADD COLUMN ready_at timestamptz;

COMMENT ON COLUMN replicas.ready_at IS
    'First time this pod passed readiness. Written once; a later restart does not move it.';

-- --- sleeps ----------------------------------------------------------------------

CREATE TABLE sleep_windows (
    id              uuid         PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id    uuid         NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    environment_id  uuid         NOT NULL,

    slept_at        timestamptz  NOT NULL,
    woke_at         timestamptz,
    wake_trigger    wake_trigger,

    -- From the wake starting to the first replica passing readiness. Null when the
    -- pod never became ready: a failed wake is not a fast one, and recording it as
    -- zero would flatter the published numbers.
    wake_latency_ms integer,

    created_at      timestamptz  NOT NULL DEFAULT now(),

    CONSTRAINT sleep_windows_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE,

    CONSTRAINT sleep_windows_wake_is_complete
        CHECK ((woke_at IS NULL) = (wake_trigger IS NULL)),

    CONSTRAINT sleep_windows_wake_follows_sleep
        CHECK (woke_at IS NULL OR woke_at >= slept_at),

    CONSTRAINT sleep_windows_latency_needs_a_wake
        CHECK (wake_latency_ms IS NULL OR woke_at IS NOT NULL),

    CONSTRAINT sleep_windows_latency_not_negative
        CHECK (wake_latency_ms IS NULL OR wake_latency_ms >= 0)
);

-- At most one open sleep per environment. Two would mean the recorder lost track of
-- which one a wake belonged to, and every latency after that would be guesswork.
CREATE UNIQUE INDEX sleep_windows_one_open_per_environment
    ON sleep_windows (environment_id)
    WHERE woke_at IS NULL;

CREATE INDEX sleep_windows_environment_idx
    ON sleep_windows (environment_id, slept_at DESC);

-- Published cold-start numbers are computed from this, per framework, so the index
-- that serves them is on the completed wakes.
CREATE INDEX sleep_windows_measured_idx
    ON sleep_windows (woke_at DESC)
    WHERE wake_latency_ms IS NOT NULL;

ALTER TABLE sleep_windows ENABLE ROW LEVEL SECURITY;

CREATE POLICY sleep_windows_in_scope ON sleep_windows
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

-- A customer reads their own sleep history and writes none of it. Written as a REVOKE
-- because 0001 grants the application role everything on every later table.
REVOKE INSERT, UPDATE, DELETE ON sleep_windows FROM ryokai_app;

-- The controller already observes pods; it now records when one became ready.
GRANT UPDATE (ready_at) ON replicas TO ryokai_conductor;

COMMENT ON TABLE sleep_windows IS
    'Every sleep and its wake, with measured latency. Written by warden, read by the dashboard and by whatever publishes the cold-start numbers.';
