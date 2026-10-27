-- Artifacts, revisions, runtime profiles and observed replicas: everything the
-- Kubernetes controller reads and writes.
--
-- The database stays authoritative and the cluster is a projection of it. That
-- ordering is what makes the controller restartable with no state of its own, and
-- what makes a rollback exact: activating revision 6 again is a single UPDATE, and
-- the cluster is made to match.

CREATE TYPE process_type AS ENUM ('web', 'worker', 'scheduler');

-- Ordered smallest to largest, so `size >= 'small'` is a valid comparison in SQL.
CREATE TYPE process_size AS ENUM ('nano', 'micro', 'small', 'medium', 'large');

CREATE TYPE replica_phase AS ENUM ('pending', 'starting', 'ready', 'unhealthy', 'stopped');

-- Composite foreign keys below need these: referencing (id, workspace_id) makes it
-- impossible to attach a revision to another workspace's environment, which is a
-- structural guarantee rather than one that depends on row-level security being on
-- and the query being written correctly.
ALTER TABLE environments ADD CONSTRAINT environments_id_workspace_key UNIQUE (id, workspace_id);
ALTER TABLE projects ADD CONSTRAINT projects_id_workspace_key UNIQUE (id, workspace_id);

CREATE TABLE artifacts (
    id            uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id    uuid        NOT NULL,

    -- Digest-pinned, always. A tag can be moved after the fact, and a revision whose
    -- image can change underneath it is not a revision.
    image_ref     text        NOT NULL,
    image_digest  text        NOT NULL,
    source_commit text,
    created_at    timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT artifacts_project_fk
        FOREIGN KEY (project_id, workspace_id) REFERENCES projects (id, workspace_id)
        ON DELETE CASCADE,
    CONSTRAINT artifacts_ref_is_digest_pinned CHECK (image_ref LIKE '%@sha256:%'),
    CONSTRAINT artifacts_digest_shape CHECK (image_digest ~ '^sha256:[0-9a-f]{64}$')
);

CREATE INDEX artifacts_project_idx ON artifacts (project_id, created_at DESC);
ALTER TABLE artifacts ADD CONSTRAINT artifacts_id_workspace_key UNIQUE (id, workspace_id);

CREATE TABLE runtime_profiles (
    id                     uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id           uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,

    -- Empty string means no HTTP probe: not every process serves HTTP, and a path of
    -- '/' would be a guess rather than a decision.
    health_check_path      text        NOT NULL DEFAULT '',

    sleep_eligible         boolean     NOT NULL DEFAULT false,
    idle_threshold_seconds integer     NOT NULL DEFAULT 600,
    created_at             timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT runtime_profiles_idle_positive CHECK (idle_threshold_seconds > 0),
    CONSTRAINT runtime_profiles_probe_path CHECK (
        health_check_path = '' OR health_check_path LIKE '/%'
    )
);

ALTER TABLE runtime_profiles ADD CONSTRAINT runtime_profiles_id_workspace_key
    UNIQUE (id, workspace_id);

COMMENT ON TABLE runtime_profiles IS
    'Immutable. Changing a size creates a new profile and a new revision, which is why resizing needs no rebuild.';

CREATE TABLE process_specs (
    id                 uuid         PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id       uuid         NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    runtime_profile_id uuid         NOT NULL,
    process_type       process_type NOT NULL,
    command            text         NOT NULL DEFAULT '',
    size               process_size NOT NULL,
    replica_floor      integer      NOT NULL DEFAULT 1,
    replica_ceiling    integer      NOT NULL DEFAULT 1,
    created_at         timestamptz  NOT NULL DEFAULT now(),

    CONSTRAINT process_specs_profile_fk
        FOREIGN KEY (runtime_profile_id, workspace_id)
        REFERENCES runtime_profiles (id, workspace_id) ON DELETE CASCADE,

    -- One spec per process type per profile: two 'web' rows would make the controller
    -- create two Deployments for the same role and the meter bill both.
    CONSTRAINT process_specs_profile_type_key UNIQUE (runtime_profile_id, process_type),

    CONSTRAINT process_specs_floor_not_negative CHECK (replica_floor >= 0),
    CONSTRAINT process_specs_ceiling_above_floor CHECK (replica_ceiling >= replica_floor),
    CONSTRAINT process_specs_ceiling_positive CHECK (replica_ceiling >= 1)
);

CREATE INDEX process_specs_profile_idx ON process_specs (runtime_profile_id);

-- A replica floor of zero means "may sleep", and only a web process can be woken by a
-- request. Enforced by the controller rather than here, because the rule spans this
-- table and runtime_profiles.sleep_eligible.
COMMENT ON COLUMN process_specs.replica_floor IS
    'Zero means the process may sleep, which is only valid for a web process on a sleep-eligible profile.';

CREATE TABLE secret_bundles (
    id               uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id     uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    environment_id   uuid        NOT NULL,
    version          integer     NOT NULL,

    -- AES-256-GCM, laid out as nonce(12) || ciphertext || tag(16). Decrypted exactly
    -- once, by the controller, when it writes the Kubernetes Secret.
    encrypted_values bytea       NOT NULL,

    -- So the dashboard can say "11 variables" without anything decrypting them.
    key_count        integer     NOT NULL DEFAULT 0,
    created_at       timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT secret_bundles_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE,
    CONSTRAINT secret_bundles_environment_version_key UNIQUE (environment_id, version),
    CONSTRAINT secret_bundles_version_positive CHECK (version >= 1),
    CONSTRAINT secret_bundles_key_count_not_negative CHECK (key_count >= 0),
    -- 12 bytes of nonce plus 16 of tag is the floor for a bundle with nothing in it.
    CONSTRAINT secret_bundles_ciphertext_long_enough CHECK (octet_length(encrypted_values) >= 28)
);

ALTER TABLE secret_bundles ADD CONSTRAINT secret_bundles_id_workspace_key
    UNIQUE (id, workspace_id);

CREATE TABLE revisions (
    id                 uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id       uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    environment_id     uuid        NOT NULL,
    artifact_id        uuid        NOT NULL,
    runtime_profile_id uuid        NOT NULL,
    secret_bundle_id   uuid,
    version            integer     NOT NULL,
    created_at         timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT revisions_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE,
    CONSTRAINT revisions_artifact_fk
        FOREIGN KEY (artifact_id, workspace_id) REFERENCES artifacts (id, workspace_id),
    CONSTRAINT revisions_profile_fk
        FOREIGN KEY (runtime_profile_id, workspace_id)
        REFERENCES runtime_profiles (id, workspace_id),
    CONSTRAINT revisions_secret_bundle_fk
        FOREIGN KEY (secret_bundle_id, workspace_id)
        REFERENCES secret_bundles (id, workspace_id),

    CONSTRAINT revisions_environment_version_key UNIQUE (environment_id, version),
    CONSTRAINT revisions_version_positive CHECK (version >= 1)
);

CREATE INDEX revisions_environment_idx ON revisions (environment_id, version DESC);
ALTER TABLE revisions ADD CONSTRAINT revisions_id_workspace_key UNIQUE (id, workspace_id);

COMMENT ON TABLE revisions IS
    'Immutable and append-only. A rollback activates an earlier row; it never edits one.';

-- The pointer the controller reconciles towards. Added after revisions exists, which
-- is why the two tables reference each other.
ALTER TABLE environments ADD COLUMN active_revision_id uuid;

ALTER TABLE environments ADD CONSTRAINT environments_active_revision_fk
    FOREIGN KEY (active_revision_id, workspace_id) REFERENCES revisions (id, workspace_id);

COMMENT ON COLUMN environments.active_revision_id IS
    'The revision meant to be serving. Null before the first deploy. The controller makes the cluster match it.';

CREATE TABLE replicas (
    id             uuid          PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id   uuid          NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    environment_id uuid          NOT NULL,
    revision_id    uuid          NOT NULL,

    -- The Kubernetes UID, not the pod name. A replacement pod can reuse a name; it is
    -- not the same pod, and billing a new pod's minutes against an old row would be
    -- wrong in the direction customers notice.
    pod_uid        text          NOT NULL UNIQUE,

    namespace      text          NOT NULL,
    pod_name       text          NOT NULL,
    process_type   process_type  NOT NULL,
    phase          replica_phase NOT NULL DEFAULT 'pending',
    node_name      text,
    started_at     timestamptz   NOT NULL DEFAULT now(),

    -- Bumped by every reconcile that still sees the pod. A row whose last_seen_at has
    -- fallen behind is how a deletion the controller missed gets noticed.
    last_seen_at   timestamptz   NOT NULL DEFAULT now(),
    stopped_at     timestamptz,

    CONSTRAINT replicas_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE,
    CONSTRAINT replicas_revision_fk
        FOREIGN KEY (revision_id, workspace_id) REFERENCES revisions (id, workspace_id)
        ON DELETE CASCADE
);

CREATE INDEX replicas_environment_idx ON replicas (environment_id, started_at DESC);
CREATE INDEX replicas_live_idx ON replicas (environment_id) WHERE stopped_at IS NULL;

COMMENT ON TABLE replicas IS
    'Observed state. The controller writes Deployments and reads pods back; nothing here is an instruction.';

-- --- row-level security -------------------------------------------------------
--
-- Same shape as every other tenant table: one column comparison against the scope
-- the API establishes per request.

ALTER TABLE artifacts ENABLE ROW LEVEL SECURITY;
CREATE POLICY artifacts_in_scope ON artifacts
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE runtime_profiles ENABLE ROW LEVEL SECURITY;
CREATE POLICY runtime_profiles_in_scope ON runtime_profiles
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE process_specs ENABLE ROW LEVEL SECURITY;
CREATE POLICY process_specs_in_scope ON process_specs
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE secret_bundles ENABLE ROW LEVEL SECURITY;
CREATE POLICY secret_bundles_in_scope ON secret_bundles
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE revisions ENABLE ROW LEVEL SECURITY;
CREATE POLICY revisions_in_scope ON revisions
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE replicas ENABLE ROW LEVEL SECURITY;
CREATE POLICY replicas_in_scope ON replicas
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());
