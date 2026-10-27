-- Deployments: the attempt to turn a commit into a running revision.
--
-- An attempt is an event with a duration and a log; a revision is an immutable
-- result. Most failed attempts never produce one, which is why they are separate
-- tables rather than a status column on `revisions`.

CREATE TYPE deployment_status AS ENUM (
    'queued',      -- accepted, waiting for a builder
    'detecting',   -- reading the repository to work out how to build it
    'building',
    'publishing',  -- pushing the image to the registry
    'releasing',   -- creating the revision and handing it to the controller
    'live',
    'failed',
    'cancelled'    -- stopped by a person, or superseded by a newer commit
);

CREATE TYPE deployment_trigger AS ENUM ('push', 'manual', 'rollback', 'api');

CREATE TYPE builder AS ENUM ('buildpack', 'dockerfile');

CREATE TYPE framework AS ENUM (
    'nextjs', 'nuxt', 'laravel', 'django', 'rails', 'go', 'node',
    'static', 'dockerfile', 'unknown'
);

CREATE TYPE log_stream AS ENUM ('stdout', 'stderr', 'platform');

CREATE TABLE github_installations (
    id                   uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,

    -- GitHub's numeric installation id, held as text because it is an identifier
    -- rather than a number anything does arithmetic on.
    installation_id      text        NOT NULL,

    account_login        text        NOT NULL,
    account_type         text        NOT NULL,
    connected_by_user_id uuid        REFERENCES users (id) ON DELETE SET NULL,

    suspended_at         timestamptz,

    -- Kept rather than deleted when the installation is removed on GitHub, so a
    -- project that has stopped building can still say why.
    removed_at           timestamptz,

    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT github_installations_workspace_key UNIQUE (workspace_id, installation_id),
    CONSTRAINT github_installations_id_numeric CHECK (installation_id ~ '^[0-9]+$'),
    CONSTRAINT github_installations_account_type
        CHECK (account_type IN ('User', 'Organization'))
);

CREATE TRIGGER github_installations_set_updated_at BEFORE UPDATE ON github_installations
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- One installation can serve several workspaces of the same owner, so this is an
-- index rather than a unique constraint.
CREATE INDEX github_installations_installation_idx
    ON github_installations (installation_id) WHERE removed_at IS NULL;

CREATE TABLE deployments (
    id              uuid               PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id    uuid               NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    environment_id  uuid               NOT NULL,

    trigger         deployment_trigger NOT NULL,
    status          deployment_status  NOT NULL DEFAULT 'queued',

    source_branch   text               NOT NULL,

    -- Empty until the repository has been read. Not nullable, because a deployment
    -- with no commit yet and one whose commit is unknown are the same thing, and two
    -- spellings of it would be checked inconsistently.
    source_commit   text               NOT NULL DEFAULT '',
    source_message  text               NOT NULL DEFAULT '',

    builder         builder            NOT NULL DEFAULT 'buildpack',
    framework       framework          NOT NULL DEFAULT 'unknown',
    root_directory  text               NOT NULL DEFAULT '',

    artifact_id     uuid,
    revision_id     uuid,

    job_name        text,
    failure_reason  text,

    queued_at       timestamptz        NOT NULL DEFAULT now(),
    started_at      timestamptz,
    finished_at     timestamptz,
    created_at      timestamptz        NOT NULL DEFAULT now(),
    updated_at      timestamptz        NOT NULL DEFAULT now(),

    CONSTRAINT deployments_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE,
    CONSTRAINT deployments_artifact_fk
        FOREIGN KEY (artifact_id, workspace_id) REFERENCES artifacts (id, workspace_id),
    CONSTRAINT deployments_revision_fk
        FOREIGN KEY (revision_id, workspace_id) REFERENCES revisions (id, workspace_id),

    CONSTRAINT deployments_commit_shape
        CHECK (source_commit = '' OR source_commit ~ '^[0-9a-f]{40}$'),

    -- A finished deployment has a start, and a reason when it failed. Checked here
    -- because a timeline with gaps is discovered weeks later by whoever is trying to
    -- explain an incident.
    CONSTRAINT deployments_finished_after_started
        CHECK (finished_at IS NULL OR started_at IS NOT NULL),
    CONSTRAINT deployments_failure_has_a_reason
        CHECK (status <> 'failed' OR failure_reason IS NOT NULL)
);

CREATE TRIGGER deployments_set_updated_at BEFORE UPDATE ON deployments
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE INDEX deployments_environment_idx ON deployments (environment_id, queued_at DESC);

-- How a builder finds work: the oldest queued deployment, cheaply.
CREATE INDEX deployments_queued_idx ON deployments (queued_at)
    WHERE status IN ('queued', 'detecting', 'building', 'publishing');

ALTER TABLE deployments ADD CONSTRAINT deployments_id_workspace_key UNIQUE (id, workspace_id);

CREATE TABLE deployment_log_lines (
    id            uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id  uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    deployment_id uuid        NOT NULL,

    -- Monotonic per deployment. Timestamps alone lose the order of lines emitted in
    -- the same millisecond, which is most of a build's output.
    sequence      integer     NOT NULL,

    stream        log_stream  NOT NULL,
    message       text        NOT NULL,
    at            timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT deployment_log_lines_deployment_fk
        FOREIGN KEY (deployment_id, workspace_id)
        REFERENCES deployments (id, workspace_id) ON DELETE CASCADE,
    CONSTRAINT deployment_log_lines_sequence_key UNIQUE (deployment_id, sequence),
    CONSTRAINT deployment_log_lines_sequence_positive CHECK (sequence >= 0)
);

CREATE INDEX deployment_log_lines_order_idx ON deployment_log_lines (deployment_id, sequence);

-- Append-only in the strong sense. A build log is read back to explain a failure and
-- to prove a secret was redacted before it was stored; one that can be edited
-- afterwards proves nothing.
REVOKE UPDATE, DELETE ON deployment_log_lines FROM ryokai_app;

COMMENT ON TABLE deployment_log_lines IS
    'Append-only. Redaction happens before insert, so the stored log never contained the secret.';

-- --- row-level security -------------------------------------------------------

ALTER TABLE github_installations ENABLE ROW LEVEL SECURITY;
CREATE POLICY github_installations_in_scope ON github_installations
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE deployments ENABLE ROW LEVEL SECURITY;
CREATE POLICY deployments_in_scope ON deployments
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE deployment_log_lines ENABLE ROW LEVEL SECURITY;
CREATE POLICY deployment_log_lines_in_scope ON deployment_log_lines
    FOR ALL USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());
