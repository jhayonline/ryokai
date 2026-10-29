-- Managed datastores: a database or a cache an environment did not have to configure.
--
-- The central decision in this file is that a datastore is its own row with its own
-- life, rather than a column on the environment. An application is rebuilt, rolled
-- back and deleted routinely; the data behind it is not. Deleting an environment must
-- not be the thing that deletes a customer's database, and a restore must be able to
-- land somewhere the old environment never knew about.
--
-- The customer never learns a hostname. The connection string arrives as a secret the
-- controller writes, network policy permits only the owning environment to reach the
-- cluster, and nothing in the API returns a host. A connection string a customer can
-- read from their own application is unavoidable; one the dashboard hands out is a
-- database reachable from anywhere that string is pasted.

CREATE TYPE datastore_engine AS ENUM ('postgres', 'valkey');

CREATE TYPE datastore_status AS ENUM (
    'requested',
    'provisioning',
    'available',
    'restoring',
    'failed',
    'deleting'
);

CREATE TYPE backup_kind AS ENUM ('scheduled', 'manual', 'pre_restore');

-- --- the datastore ----------------------------------------------------------------

CREATE TABLE datastores (
    id              uuid             PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id    uuid             NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    environment_id  uuid             NOT NULL,

    engine          datastore_engine NOT NULL,
    status          datastore_status NOT NULL DEFAULT 'requested',
    size            process_size     NOT NULL DEFAULT 'nano',

    -- What the customer calls it, and the variable its connection string arrives as.
    name            text             NOT NULL CHECK (name ~ '^[a-z][a-z0-9_]{0,38}[a-z0-9]$'),

    -- Where it actually lives. Written by the steward, never by the customer: which
    -- cluster a database sits on is an operational fact, and a customer who could
    -- choose it could choose somebody else's.
    cluster_name    text             NOT NULL DEFAULT '',
    database_name   text             NOT NULL DEFAULT '',
    role_name       text             NOT NULL DEFAULT '',

    dedicated       boolean          NOT NULL DEFAULT false,
    retention_days  integer          NOT NULL DEFAULT 7 CHECK (retention_days BETWEEN 1 AND 365),

    failure_reason  text,
    available_at    timestamptz,

    created_at      timestamptz      NOT NULL DEFAULT now(),
    updated_at      timestamptz      NOT NULL DEFAULT now(),
    deleted_at      timestamptz,

    CONSTRAINT datastores_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE,

    -- Referenced by backups and restores, which carry the workspace so row-level
    -- security on them stands on its own rather than on a join.
    CONSTRAINT datastores_id_workspace_key UNIQUE (id, workspace_id),

    -- A datastore that reports itself available must say where it is. The status is
    -- what the dashboard shows and what the controller injects a secret from, so an
    -- available row with no database name would be an environment told to connect to
    -- nothing.
    CONSTRAINT datastores_available_is_located CHECK (
        status <> 'available'
        OR (cluster_name <> '' AND database_name <> '' AND role_name <> '')
    ),

    CONSTRAINT datastores_available_has_a_time CHECK (
        (status = 'available') <= (available_at IS NOT NULL)
    ),

    CONSTRAINT datastores_failure_has_a_reason CHECK (
        status <> 'failed' OR failure_reason IS NOT NULL
    )
);

-- One name per environment, and only among the living. A deleted datastore's name
-- comes free again, which it must: a customer who removes `cache` and makes another
-- should not have to call the second one `cache2` forever.
CREATE UNIQUE INDEX datastores_name_per_environment
    ON datastores (environment_id, name)
    WHERE deleted_at IS NULL;

CREATE INDEX datastores_workspace_idx ON datastores (workspace_id, created_at DESC);

CREATE INDEX datastores_environment_idx
    ON datastores (environment_id)
    WHERE deleted_at IS NULL;

COMMENT ON TABLE datastores IS
    'A managed database or cache belonging to an environment. Its own row with its own life, because the data outlives the application in front of it.';

COMMENT ON COLUMN datastores.available_at IS
    'First time it accepted a connection. Billing starts here rather than at request: a database nobody can reach is not one they have.';

-- --- backups ----------------------------------------------------------------------

CREATE TABLE datastore_backups (
    id              uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id    uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    datastore_id    uuid        NOT NULL,

    kind            backup_kind NOT NULL,
    object_key      text        NOT NULL,
    size_bytes      bigint      NOT NULL DEFAULT 0 CHECK (size_bytes >= 0),

    started_at      timestamptz NOT NULL DEFAULT now(),
    -- Null while running, and forever for one that never finished. An incomplete
    -- backup is not a backup, and the restore screen must never offer it as a point
    -- to go back to.
    completed_at    timestamptz,
    failure_reason  text,

    -- Stored rather than computed from the tier. A customer who downgrades should not
    -- silently shorten the life of a backup already taken, and one who upgrades has
    -- not retroactively bought longer retention on last week's.
    expires_at      timestamptz NOT NULL,

    created_at      timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT datastore_backups_datastore_fk
        FOREIGN KEY (datastore_id, workspace_id)
        REFERENCES datastores (id, workspace_id) ON DELETE CASCADE,

    CONSTRAINT datastore_backups_completion_follows_start
        CHECK (completed_at IS NULL OR completed_at >= started_at)
);

-- The restore screen's query: the completed backups for one datastore, newest first.
CREATE INDEX datastore_backups_restorable_idx
    ON datastore_backups (datastore_id, completed_at DESC)
    WHERE completed_at IS NOT NULL;

CREATE INDEX datastore_backups_expiry_idx ON datastore_backups (expires_at);

COMMENT ON TABLE datastore_backups IS
    'One recorded backup. A row here claims something restorable exists in object storage; only a restore proves it, which is why the drills are scheduled rather than intended.';

-- --- restores ---------------------------------------------------------------------

CREATE TABLE datastore_restores (
    id                     uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id           uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,

    -- Kept by id without a foreign key to the source: the datastore being restored
    -- from may later be deleted, and the record of what was restored from where is
    -- exactly what somebody will ask for afterwards.
    source_datastore_id    uuid        NOT NULL,
    target_datastore_id    uuid        NOT NULL,
    backup_id              uuid,

    recovery_target        timestamptz NOT NULL,
    requested_by_user_id   uuid        REFERENCES users (id) ON DELETE SET NULL,

    started_at             timestamptz NOT NULL DEFAULT now(),
    completed_at           timestamptz,
    failure_reason         text,

    created_at             timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT datastore_restores_target_fk
        FOREIGN KEY (target_datastore_id, workspace_id)
        REFERENCES datastores (id, workspace_id) ON DELETE CASCADE,

    -- A restore never lands on top of its source. Overwriting the only copy turns a
    -- misjudged recovery target into permanent loss, so the platform restores into a
    -- new datastore and lets the customer switch once they have looked at it.
    CONSTRAINT datastore_restores_lands_elsewhere
        CHECK (target_datastore_id <> source_datastore_id)
);

CREATE INDEX datastore_restores_source_idx
    ON datastore_restores (source_datastore_id, started_at DESC);

COMMENT ON TABLE datastore_restores IS
    'A restore, recorded in its own right. Restores are the one operation customers perform while frightened, and who restored what to when is what they ask for afterwards.';

-- --- isolation --------------------------------------------------------------------

ALTER TABLE datastores ENABLE ROW LEVEL SECURITY;

-- The WITH CHECK does a second job here. Only roles without BYPASSRLS are subject to
-- a policy, which in practice means the application role alone — so bounding the
-- statuses it may leave behind says, in one line, that the web tier can ask for a
-- datastore and ask for it to go away, and can never declare one ready.
--
-- That matters because `available` is what makes the controller inject a connection
-- string. A web tier that could write it could point an environment at a database
-- that was never created, and the first sign would be an application that will not
-- start for reasons nobody can see.
CREATE POLICY datastores_in_scope ON datastores
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (
        workspace_id = current_workspace_id()
        AND status IN ('requested', 'deleting')
    );

ALTER TABLE datastore_backups ENABLE ROW LEVEL SECURITY;
CREATE POLICY datastore_backups_in_scope ON datastore_backups
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE datastore_restores ENABLE ROW LEVEL SECURITY;
CREATE POLICY datastore_restores_in_scope ON datastore_restores
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

-- A customer asks for datastores and restores and reads their backups; the platform
-- is what records a backup. Written as REVOKEs because 0001 grants the application
-- role everything on every later table.
REVOKE INSERT, UPDATE, DELETE ON datastore_backups FROM ryokai_app;

-- Nor may it decide where a database lives. Which cluster, which database name and
-- which role are the steward's to write, and a web tier that could set `cluster_name`
-- could point an environment at somebody else's cluster. The policy above already
-- stops it declaring one available; this stops it describing where.
REVOKE UPDATE ON datastores FROM ryokai_app;
GRANT UPDATE (name, size, retention_days, status, deleted_at, updated_at)
    ON datastores TO ryokai_app;
