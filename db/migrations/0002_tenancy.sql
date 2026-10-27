-- Tenancy: the workspace, the identity, and the link between them.

CREATE TYPE workspace_status AS ENUM ('active', 'suspended', 'closed');

-- Ordered least to most privileged. Postgres compares enum values by declaration
-- order, so `role >= 'maintainer'` is a valid authorisation check in SQL.
CREATE TYPE member_role AS ENUM ('observer', 'engineer', 'maintainer', 'owner');

CREATE TABLE workspaces (
    id          uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    name        text        NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 80),
    slug        text        NOT NULL UNIQUE,
    status      workspace_status NOT NULL DEFAULT 'active',
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz,

    -- The slug appears in hostnames, so the database enforces what DNS allows
    -- rather than trusting every call site to validate it.
    CONSTRAINT workspaces_slug_format CHECK (slug ~ '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?$')
);

CREATE TRIGGER workspaces_set_updated_at BEFORE UPDATE ON workspaces
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE INDEX workspaces_active_idx ON workspaces (id) WHERE deleted_at IS NULL;

CREATE TABLE users (
    id                uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    email             text        NOT NULL,
    name              text        NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 80),
    email_verified_at timestamptz,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    deleted_at        timestamptz,

    -- Lowercased on write, so uniqueness is case-insensitive without citext and
    -- without a functional index that every lookup has to remember to match.
    CONSTRAINT users_email_lowercase CHECK (email = lower(email)),
    CONSTRAINT users_email_shape CHECK (email ~ '^[^@[:space:]]+@[^@[:space:]]+\.[^@[:space:]]+$')
);

CREATE TRIGGER users_set_updated_at BEFORE UPDATE ON users
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Unique among live users only: a deleted account must not block the address
-- forever, and a returning customer should be able to sign up again.
CREATE UNIQUE INDEX users_email_key ON users (email) WHERE deleted_at IS NULL;

CREATE TABLE members (
    id                  uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id        uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    user_id             uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role                member_role NOT NULL,
    invited_by_user_id  uuid        REFERENCES users (id) ON DELETE SET NULL,
    accepted_at         timestamptz,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),

    -- One role per user per workspace. Two rows would make authorisation depend on
    -- which one a query happened to read first.
    CONSTRAINT members_workspace_user_key UNIQUE (workspace_id, user_id)
);

CREATE TRIGGER members_set_updated_at BEFORE UPDATE ON members
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE INDEX members_workspace_idx ON members (workspace_id);
CREATE INDEX members_user_idx ON members (user_id);

-- Every workspace needs at least one owner. That is an invariant across rows rather
-- than within one, so it is enforced by the application on member removal and
-- role change, and audited by a periodic check. Recorded here so the next reader
-- knows the gap is deliberate.
COMMENT ON TABLE members IS
    'A user''s place in a workspace. The "at least one owner" invariant is enforced in the application, not by a constraint.';
