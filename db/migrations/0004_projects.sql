-- Projects, where their code comes from, and the environments that run it.
--
-- The deployable unit is the environment, not the project: an environment is what
-- has a URL, secrets, a database and a bill.

CREATE TYPE git_provider AS ENUM ('github');

CREATE TYPE environment_kind AS ENUM ('production', 'preview');

CREATE TYPE environment_status AS ENUM (
    'created',    -- exists, never deployed
    'deploying',
    'running',
    'sleeping',   -- scaled to zero on idle; no compute charge accruing
    'suspended',  -- stopped for zero balance or a spending limit; data retained
    'failed',     -- last deployment failed; the previous revision may still serve
    'archived'
);

CREATE TABLE projects (
    id           uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    name         text        NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 80),
    slug         text        NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    updated_at   timestamptz NOT NULL DEFAULT now(),
    deleted_at   timestamptz,

    CONSTRAINT projects_slug_format CHECK (slug ~ '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?$')
);

CREATE TRIGGER projects_set_updated_at BEFORE UPDATE ON projects
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Unique within a workspace and among live rows only, so a deleted project does not
-- reserve its name forever.
CREATE UNIQUE INDEX projects_workspace_slug_key
    ON projects (workspace_id, slug) WHERE deleted_at IS NULL;

CREATE TABLE git_sources (
    id                   uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id           uuid        NOT NULL UNIQUE REFERENCES projects (id) ON DELETE CASCADE,
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    provider             git_provider NOT NULL,

    -- The provider's installation, not a user's token: access survives the
    -- connecting user leaving the workspace.
    installation_id      text        NOT NULL,

    -- The provider's stable numeric id, which survives a repository rename.
    repository_id        text        NOT NULL,

    -- owner/name, for display only. Goes stale after a rename, and that is fine.
    repository_full_name text        NOT NULL,

    default_branch       text        NOT NULL,
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER git_sources_set_updated_at BEFORE UPDATE ON git_sources
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE INDEX git_sources_workspace_idx ON git_sources (workspace_id);

-- One repository may back several projects (a monorepo deployed as several services,
-- each with its own root directory), so this is an index rather than a constraint.
CREATE INDEX git_sources_repository_idx ON git_sources (provider, repository_id);

CREATE TABLE environments (
    id             uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id     uuid        NOT NULL REFERENCES projects (id) ON DELETE CASCADE,

    -- Denormalised from the project so tenant isolation and billing never need a join.
    workspace_id   uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,

    name           text        NOT NULL,
    kind           environment_kind   NOT NULL,
    status         environment_status NOT NULL DEFAULT 'created',
    branch         text        NOT NULL,

    -- Subdirectory to build from. Empty string means the repository root; NULL would
    -- make every consumer handle two spellings of the same thing.
    root_directory text        NOT NULL DEFAULT '',

    -- Set at creation and immutable: moving a running environment between regions is
    -- a migration, not an update.
    region         text        NOT NULL,

    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    deleted_at     timestamptz,

    CONSTRAINT environments_name_format CHECK (name ~ '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?$')
);

CREATE TRIGGER environments_set_updated_at BEFORE UPDATE ON environments
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE UNIQUE INDEX environments_project_name_key
    ON environments (project_id, name) WHERE deleted_at IS NULL;

-- Exactly one production environment per project.
CREATE UNIQUE INDEX environments_one_production_per_project
    ON environments (project_id) WHERE kind = 'production' AND deleted_at IS NULL;

CREATE INDEX environments_workspace_idx ON environments (workspace_id) WHERE deleted_at IS NULL;

-- The workers poll for environments needing attention; this is the shape of that query.
CREATE INDEX environments_status_idx ON environments (status) WHERE deleted_at IS NULL;
