-- The role the Kubernetes controller connects as.
--
-- The controller reconciles every workspace: that is its job, not a privilege
-- escalation, and expressing it as one role attribute is clearer than a policy on
-- every tenant table that says `true` — fifteen of which are easy to get subtly
-- wrong and impossible to read as a whole.
--
-- It is deliberately a different role from the application's. ryokai_app serves
-- tenant requests and must never be able to read across workspaces; ryokai_conductor
-- reads across workspaces and is never exposed to a request. The isolation tests
-- assert both halves, so a future grant that blurs them fails CI.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_conductor') THEN
        CREATE ROLE ryokai_conductor LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_conductor;
GRANT USAGE ON SCHEMA public TO ryokai_conductor;

-- Reads desired state, writes observed state. No DDL, and no DELETE on anything a
-- customer owns: a controller that can drop a revision is a controller that can lose
-- a rollback target.
GRANT SELECT ON
    workspaces, projects, environments, revisions, artifacts,
    runtime_profiles, process_specs, secret_bundles
TO ryokai_conductor;

GRANT SELECT, INSERT, UPDATE ON replicas TO ryokai_conductor;
GRANT UPDATE (status, updated_at) ON environments TO ryokai_conductor;
GRANT SELECT, INSERT ON audit_log_entries TO ryokai_conductor;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_conductor;
