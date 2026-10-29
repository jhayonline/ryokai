-- The warden: what may sleep, and what every wake cost.
--
-- KEDA owns the mechanism — holding a request, scaling zero to one — and this owns
-- the policy and the evidence. Keeping policy out of KEDA means replacing it later is
-- a component swap rather than an architecture change.
--
-- It observes and records. It does not scale anything itself: the controller is the
-- only thing that writes to the cluster, and a second writer would be two sources of
-- truth for what should be running.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_warden') THEN
        CREATE ROLE ryokai_warden LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_warden;
GRANT USAGE ON SCHEMA public TO ryokai_warden;

-- The chain from an environment to whether its web process may sleep:
-- environment → revision → runtime_profile → process_spec. Plus replicas, which is
-- how it sees a sleep begin and a wake finish.
GRANT SELECT ON
    workspaces, projects, environments, revisions, runtime_profiles, process_specs,
    replicas, deployments
TO ryokai_warden;

GRANT SELECT, INSERT, UPDATE ON sleep_windows TO ryokai_warden;

-- Moves an environment between running and sleeping, and nothing else about it. It
-- must never be able to clear an active revision or soft-delete one: an environment
-- that sleeps has lost no data, and the grant is what guarantees that however wrong
-- the logic above it gets.
GRANT UPDATE (status, updated_at) ON environments TO ryokai_warden;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_warden;

-- Not granted: wallets, ledger_entries, top_ups, secret_bundles, user_credentials,
-- usage_ticks. The warden decides when compute stops; it has no business writing what
-- that costs, and the meter reaching the same answer independently is the check.

COMMENT ON ROLE ryokai_warden IS
    'Records sleeps and measures wakes. Moves an environment between running and sleeping; cannot touch money, secrets or revisions.';
