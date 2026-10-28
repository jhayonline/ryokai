-- Releasing: binding a built artifact to an environment as a revision.
--
-- Its own role, deliberately. The builder produces artifacts and the controller runs
-- revisions; neither can create one, so the step that turns "an image exists" into
-- "this is what production should be" is a single narrow grant that can be read in one
-- sitting.
--
-- It cannot pick an arbitrary image either: its only rule is to promote the artifact a
-- deployment already recorded, bound to that environment's current secrets and the
-- shape detection worked out.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_releaser') THEN
        CREATE ROLE ryokai_releaser LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_releaser;
GRANT USAGE ON SCHEMA public TO ryokai_releaser;

GRANT SELECT ON
    workspaces, projects, environments, deployments, artifacts,
    runtime_profiles, process_specs, secret_bundles, revisions, replicas
TO ryokai_releaser;

-- Creates revisions. Never updates or deletes one: a revision is immutable, and the
-- rollback target of an incident three months from now depends on it staying that way.
GRANT INSERT ON revisions TO ryokai_releaser;

-- Points an environment at a revision, and takes it back when the new one will not go
-- ready. Column-scoped, so it cannot touch a name, a region or a branch.
GRANT UPDATE (active_revision_id, status, updated_at) ON environments TO ryokai_releaser;

GRANT UPDATE (revision_id, status, failure_reason, finished_at, updated_at)
    ON deployments TO ryokai_releaser;

GRANT SELECT, INSERT ON deployment_log_lines TO ryokai_releaser;
GRANT SELECT, INSERT ON audit_log_entries TO ryokai_releaser;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_releaser;

-- Not granted: secret_bundles beyond SELECT, wallets, members, users, artifacts
-- beyond SELECT. It promotes what exists; it does not create or read anything it
-- would have no reason to.

-- --- why a pod is not ready ---------------------------------------------------
--
-- Kubernetes knows — "CrashLoopBackOff: back-off 5m0s restarting failed container" —
-- and until now the platform threw it away, leaving a developer with a deploy that
-- would not go live and no way to find out why.

ALTER TABLE replicas ADD COLUMN detail text;

COMMENT ON COLUMN replicas.detail IS
    'The container waiting reason and message, as Kubernetes reported it. What a developer needs when a deploy will not go ready.';

GRANT UPDATE (detail) ON replicas TO ryokai_conductor;
