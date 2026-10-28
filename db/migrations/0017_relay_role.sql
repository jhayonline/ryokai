-- The log service's role.
--
-- Read-only, and narrow even by that standard: build log lines, and just enough about
-- deployments, environments and replicas to know which pods belong to which
-- environment. It holds no INSERT or UPDATE anywhere.
--
-- It needs no membership checks of its own. A viewer arrives with a short-lived token
-- the API minted after checking their membership and capability, so this process
-- verifies a signature rather than re-deciding who may see what. That keeps the one
-- component holding long-lived streaming connections from also holding the
-- authorisation logic.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_relay') THEN
        CREATE ROLE ryokai_relay LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_relay;
GRANT USAGE ON SCHEMA public TO ryokai_relay;

GRANT SELECT ON deployment_log_lines, deployments, environments, revisions, replicas
    TO ryokai_relay;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_relay;

-- Not granted, deliberately: secret_bundles, user_credentials, wallets, members,
-- users, audit_log_entries. A log service has no reason to read any of them, and this
-- is the process most exposed to the public internet.
