-- Metering: its own role, and a very small one.
--
-- The meter reads lifetimes and appends ticks. That is all it can do: it cannot read
-- a secret, cannot touch a wallet, cannot change an environment, and — the one that
-- matters most — cannot update or delete a tick it has already written. A metering
-- process able to rewrite its own history is a process whose output nobody can defend
-- in a billing dispute.
--
-- It holds no Kubernetes credentials either. Compute usage is derived from the
-- `replicas` table the controller observes the cluster into, not from the cluster, so
-- the meter and the cluster are never two sources of truth that can disagree.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_meter') THEN
        CREATE ROLE ryokai_meter LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_meter;
GRANT USAGE ON SCHEMA public TO ryokai_meter;

-- What a minute costs comes from the replica's revision, so the chain from a pod to a
-- process size has to be readable: replica → revision → runtime_profile → process_spec.
GRANT SELECT ON
    workspaces, projects, environments, revisions, runtime_profiles, process_specs,
    replicas, deployments
TO ryokai_meter;

-- Appends. No UPDATE, no DELETE, deliberately and permanently.
GRANT SELECT, INSERT ON usage_ticks TO ryokai_meter;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_meter;

-- Not granted: secret_bundles, user_credentials, wallets, members, users, artifacts,
-- deployment_log_lines. None of them is needed to count a minute, and a billing
-- process is a poor place to keep a credential it has no use for.

COMMENT ON ROLE ryokai_meter IS
    'Accrues usage ticks. SELECT on lifetimes, INSERT on usage_ticks, and nothing else. No UPDATE or DELETE on usage_ticks at all.';
