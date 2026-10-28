-- The treasury: the only thing that may move money.
--
-- It turns accrued usage into debits, credits settled payments, enforces the spending
-- limit, and suspends a workspace whose balance has run out. Nothing that serves a
-- web request holds any of these grants, so a compromised web tier cannot mint a
-- balance, and nothing — including this role — can rewrite the ledger once written.
--
-- It is also the only component that acts on a customer's behalf when nobody is
-- logged in, which is the whole reason enforcement lives here rather than in the API:
-- a wallet runs dry at three in the morning just as easily as at noon.

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'ryokai_treasury') THEN
        CREATE ROLE ryokai_treasury LOGIN PASSWORD 'ryokai' BYPASSRLS NOSUPERUSER
            NOCREATEDB NOCREATEROLE NOINHERIT;
    END IF;
END
$$;

GRANT CONNECT ON DATABASE ryokai TO ryokai_treasury;
GRANT USAGE ON SCHEMA public TO ryokai_treasury;

-- top_ups and wallets are named explicitly rather than left to the default
-- privileges below: those apply only to tables created after the statement runs, and
-- both of these were created by the previous migration.
GRANT SELECT ON
    workspaces, members, users, projects, environments, usage_ticks, budget_rules,
    top_ups
TO ryokai_treasury;

-- Appends. No UPDATE and no DELETE, ever: the ledger is the authority a balance is
-- reconciled against, and an authority its own writer can edit is not one.
GRANT SELECT, INSERT ON ledger_entries TO ryokai_treasury;

-- The cached balance, the settlement cursor, the sub-pesewa carry, and the two
-- timestamps that throttle a notification and record a suspension. Column-scoped, so
-- it cannot change a workspace's currency or its configured threshold.
GRANT SELECT ON wallets TO ryokai_treasury;
GRANT UPDATE (
    balance_pesewas,
    unsettled_micropesewas,
    usage_settled_through,
    balance_reconciled_at,
    low_balance_notified_at,
    suspended_at,
    updated_at
) ON wallets TO ryokai_treasury;

-- Settles a payment the provider confirmed. It may not invent one: INSERT on top_ups
-- belongs to the web tier, which creates a pending attempt before redirecting.
GRANT UPDATE (status, settled_at, failure_reason, fee_pesewas, account_hint, updated_at)
    ON top_ups TO ryokai_treasury;

-- Stops and restarts compute. Column-scoped to the status and nothing else: it must
-- never be able to clear an active revision, rename an environment or move its
-- region, and it must never delete one — suspension retains every byte.
GRANT UPDATE (status, updated_at) ON environments TO ryokai_treasury;

GRANT UPDATE (notified_at, triggered_at, updated_at) ON budget_rules TO ryokai_treasury;

GRANT SELECT, INSERT ON audit_log_entries TO ryokai_treasury;

ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO ryokai_treasury;

-- Not granted: secret_bundles, user_credentials, artifacts, revisions, git_sources,
-- github_installations, deployment_log_lines. None of them is needed to move money,
-- and the process that moves money is the worst place to keep a credential it has no
-- use for.

COMMENT ON ROLE ryokai_treasury IS
    'Settles usage into debits, credits confirmed payments, enforces limits and suspends on zero. Appends to the ledger and can never edit it.';
