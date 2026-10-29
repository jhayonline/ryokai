-- Sending what the treasury decided to say.
--
-- The drain has to read across every workspace, which is exactly what row-level
-- security stops the request-handling role from doing — and that restriction is worth
-- more than the convenience of reusing it. So the sender gets a role of its own:
-- enough to read an unsent notice and the address it goes to, and enough to record
-- what happened to it. Nothing else.
--
-- It is not a request handler. It runs on a schedule, holds the mail credentials, and
-- is the only thing in the platform that is both able to read every workspace's
-- notices and able to send mail — which is why it can do nothing else at all.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_postman') THEN
        CREATE ROLE ryokai_postman LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_postman;
GRANT USAGE ON SCHEMA public TO ryokai_postman;

-- The notice, the workspace it belongs to, and the owner to send it to.
GRANT SELECT ON notifications, workspaces, members, users TO ryokai_postman;

-- Marks the outcome and nothing else: it cannot invent a notice, change its wording,
-- or make one disappear.
GRANT UPDATE (sent_at, failed_at, failure_reason) ON notifications TO ryokai_postman;

-- Not granted: wallets, ledger_entries, top_ups, secret_bundles, user_credentials.
-- A process that sends email has no reason to be able to read a balance, and the one
-- that can read every workspace is the worst place to put that reason.

COMMENT ON ROLE ryokai_postman IS
    'Drains the notification outbox. Reads notices across workspaces and records what happened to each; cannot write one or read anything financial.';
