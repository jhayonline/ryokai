-- Foundations every later migration depends on: the application role, the
-- updated_at trigger, and the session accessor that row-level security reads.

-- The role the application connects as. Deliberately minimal: it may read and write
-- rows, and it may not create objects, and it must never hold BYPASSRLS — row-level
-- security is this platform's tenant boundary, not a hint.
--
-- No password here, or in any of the nine worker roles that follow in later
-- migrations. A password in the schema is a password in the repository: every database
-- these migrations build would share it, and a managed Postgres refuses it outright
-- rather than storing something that weak. Passwords are set separately, by
-- db/role-passwords.ts, which is also what lets development choose a deliberately
-- trivial one without that choice reaching production.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_app') THEN
        CREATE ROLE ryokai_app LOGIN NOBYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_app;
GRANT USAGE ON SCHEMA public TO ryokai_app;

-- Every table created from here on is readable and writable by the application role,
-- without a grant in each migration.
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO ryokai_app;
ALTER DEFAULT PRIVILEGES IN SCHEMA public
    GRANT USAGE, SELECT ON SEQUENCES TO ryokai_app;

-- Maintains updated_at without the application having to remember to.
CREATE FUNCTION set_updated_at() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    NEW.updated_at := now();
    RETURN NEW;
END
$$;

COMMENT ON FUNCTION set_updated_at() IS
    'BEFORE UPDATE trigger: stamps updated_at. Attached by every table that has one.';

-- The workspace the current transaction is acting for, set per request by the API.
--
-- Returns NULL when unset, which makes every policy that compares against it match
-- no rows. A request that forgets to establish its workspace therefore sees nothing,
-- rather than seeing everything.
CREATE FUNCTION current_workspace_id() RETURNS uuid
LANGUAGE sql STABLE AS $$
    SELECT nullif(current_setting('ryokai.workspace_id', true), '')::uuid
$$;

COMMENT ON FUNCTION current_workspace_id() IS
    'Workspace scope for row-level security. NULL when unset, so policies fail closed.';
