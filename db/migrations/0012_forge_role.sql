-- The role the build worker connects as.
--
-- Like the controller, the builder works across every workspace and never serves a
-- request, so BYPASSRLS is a statement of what it is rather than a privilege it
-- borrowed. Unlike the controller, it creates artifacts — that is its output — but it
-- still holds no DELETE on anything and cannot touch revisions, secrets or wallets.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_forge') THEN
        CREATE ROLE ryokai_forge LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_forge;
GRANT USAGE ON SCHEMA public TO ryokai_forge;

GRANT SELECT ON
    workspaces, projects, environments, git_sources, github_installations,
    runtime_profiles, process_specs
TO ryokai_forge;

-- Reads the work and reports on it.
GRANT SELECT, UPDATE ON deployments TO ryokai_forge;

-- Its output: an image that exists, recorded so a revision can point at it.
GRANT SELECT, INSERT ON artifacts TO ryokai_forge;

-- Append-only, which the REVOKE in 0011 already establishes for everyone.
GRANT SELECT, INSERT ON deployment_log_lines TO ryokai_forge;

GRANT SELECT, INSERT ON audit_log_entries TO ryokai_forge;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_forge;

-- Not granted, deliberately: revisions, secret_bundles, wallets, members, users. A
-- build worker that can write a revision can put an unbuilt image into production,
-- and one that can read a secret bundle has no reason to.
