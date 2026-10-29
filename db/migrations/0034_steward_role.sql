-- The steward: provisions managed datastores, backs them up, restores them.
--
-- A separate component from the controller rather than more work inside it, because
-- the two need different and unusually dangerous credentials. The controller holds
-- the Kubernetes API; the steward additionally holds superuser on the clusters that
-- store every customer's data. Merging them would mean a bug in revision
-- reconciliation sat behind the credential that can read every tenant database.
--
-- What it may do in this database is narrow. It writes where a datastore lives and
-- whether it is ready, records backups, and records restores. It cannot create a
-- datastore — a database nobody asked for should not be able to appear — and it
-- cannot delete one, because the row is the only record that the data in object
-- storage belongs to somebody.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_steward') THEN
        CREATE ROLE ryokai_steward LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_steward;
GRANT USAGE ON SCHEMA public TO ryokai_steward;

-- The chain from a datastore to the namespace its environment runs in, which is what
-- the network policy and the injected secret are keyed on.
GRANT SELECT ON workspaces, projects, environments, datastores TO ryokai_steward;

-- Where a datastore lives and whether it is ready. Not its name, size or retention:
-- those are the customer's, and a steward that could rename a datastore could
-- silently change the variable an application reads its connection string from.
GRANT UPDATE (
    status, cluster_name, database_name, role_name, dedicated,
    failure_reason, available_at, updated_at
) ON datastores TO ryokai_steward;

-- Backups are the steward's to record and retention's to remove, so this is the one
-- place it may delete: an expired backup row with no object behind it would offer a
-- restore point that does not exist.
GRANT SELECT, INSERT, UPDATE, DELETE ON datastore_backups TO ryokai_steward;

-- Restores are started by the customer and finished by the steward.
GRANT SELECT, UPDATE ON datastore_restores TO ryokai_steward;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_steward;

-- Deliberately not granted: INSERT or DELETE on datastores, so a database cannot
-- appear unasked and a row cannot vanish while its data remains; secret_bundles,
-- because the connection string it produces is written by the controller into the
-- environment's Kubernetes Secret and never joins the customer's own variables;
-- wallets, ledger_entries and usage_ticks, because what a datastore costs is the
-- meter's to count from the same row everything else is counted from.

COMMENT ON ROLE ryokai_steward IS
    'Provisions managed datastores and records their backups and restores. Holds superuser on the tenant data clusters, which is why it holds almost nothing here.';
