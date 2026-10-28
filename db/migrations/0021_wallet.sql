-- The money path: a ledger, the payments that credit it, and a spending limit.
--
-- The invariant everything else rests on is that a wallet's balance equals the sum of
-- its ledger. The balance column is a cached rollup for reading; the ledger is the
-- authority. A scheduled reconciliation recomputes one from the other and alerts on
-- any difference, because a wallet whose balance has silently diverged from its
-- history cannot be explained to a customer.
--
-- Integer pesewas throughout. No floating point anywhere in this file, in the workers
-- that write it, or in the pages that read it.

CREATE TYPE ledger_kind AS ENUM (
    'topup',
    'usage_debit',
    'adjustment',
    'refund',
    'reversal'
);

CREATE TYPE topup_status AS ENUM ('pending', 'succeeded', 'failed', 'abandoned');

CREATE TYPE payment_channel AS ENUM ('mtn_momo', 'telecel_cash', 'at_money', 'card');

CREATE TYPE budget_action AS ENUM ('notify', 'notify_and_stop');

-- --- what the wallet needs to settle usage ---------------------------------

ALTER TABLE wallets
    -- Accrued usage too small to be a whole pesewa. Carried rather than rounded away:
    -- a nano minute is 0.069 pesewas, so rounding each settlement to a whole pesewa
    -- would lose or invent money on every pass, and always in the same direction.
    ADD COLUMN unsettled_micropesewas bigint NOT NULL DEFAULT 0
        CHECK (unsettled_micropesewas >= 0),

    -- The high-water mark. The next window starts after this minute, which is what
    -- makes settlement idempotent without consulting the ledger.
    ADD COLUMN usage_settled_through timestamptz,

    ADD COLUMN low_balance_notified_at timestamptz,
    ADD COLUMN suspended_at timestamptz;

COMMENT ON COLUMN wallets.unsettled_micropesewas IS
    'Sub-pesewa usage carried between settlements. The live figure a customer sees is balance minus this.';

-- --- payments ---------------------------------------------------------------

CREATE TABLE top_ups (
    id                  uuid            PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id        uuid            NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    wallet_id           uuid            NOT NULL REFERENCES wallets (id) ON DELETE CASCADE,

    provider            text            NOT NULL,
    provider_reference  text            NOT NULL,

    channel             payment_channel NOT NULL,
    status              topup_status    NOT NULL DEFAULT 'pending',

    amount_pesewas      bigint          NOT NULL CHECK (amount_pesewas > 0),

    -- What the provider and the levies took. Shown in the flow: a customer who tops
    -- up GHS 50 and sees GHS 50 credited while their phone says something else will
    -- open a ticket, and they will be right to.
    fee_pesewas         bigint          NOT NULL DEFAULT 0 CHECK (fee_pesewas >= 0),

    account_hint        text,
    failure_reason      text,
    initiated_by_user_id uuid           REFERENCES users (id) ON DELETE SET NULL,

    created_at          timestamptz     NOT NULL DEFAULT now(),
    updated_at          timestamptz     NOT NULL DEFAULT now(),
    settled_at          timestamptz,

    -- The idempotency key, and the single most important constraint in this file.
    -- Providers retry webhooks; without this a retry credits twice.
    CONSTRAINT top_ups_provider_reference_key UNIQUE (provider, provider_reference),

    CONSTRAINT top_ups_settled_has_a_time
        CHECK ((status = 'succeeded') = (settled_at IS NOT NULL)),

    CONSTRAINT top_ups_failure_has_a_reason
        CHECK (status <> 'failed' OR failure_reason IS NOT NULL),

    CONSTRAINT top_ups_account_hint_is_a_hint
        CHECK (account_hint IS NULL OR length(account_hint) <= 8)
);

CREATE TRIGGER top_ups_set_updated_at BEFORE UPDATE ON top_ups
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE INDEX top_ups_workspace_idx ON top_ups (workspace_id, created_at DESC);

-- Pending attempts the sweeper has to age out. Partial, because settled rows are the
-- overwhelming majority and none of them is ever scanned for this.
CREATE INDEX top_ups_pending_idx ON top_ups (created_at) WHERE status = 'pending';

-- --- the ledger ---------------------------------------------------------------

CREATE TABLE ledger_entries (
    id                   uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id         uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    wallet_id            uuid        NOT NULL REFERENCES wallets (id) ON DELETE CASCADE,

    kind                 ledger_kind NOT NULL,

    -- Signed, so that a sum is a sum. Inferring the sign from the kind would make
    -- every reader of this table responsible for getting it right.
    amount_pesewas       bigint      NOT NULL,
    balance_after_pesewas bigint     NOT NULL,

    top_up_id            uuid        REFERENCES top_ups (id) ON DELETE SET NULL,
    period_start         timestamptz,
    period_end           timestamptz,
    reverses_entry_id    uuid        REFERENCES ledger_entries (id) ON DELETE SET NULL,
    actor_user_id        uuid        REFERENCES users (id) ON DELETE SET NULL,
    reason               text,

    created_at           timestamptz NOT NULL DEFAULT now(),

    -- Money in is positive, money out is negative. A usage debit that credited a
    -- wallet would be a refund nobody authorised.
    CONSTRAINT ledger_entries_sign_matches_kind CHECK (
        CASE kind
            WHEN 'topup'       THEN amount_pesewas > 0
            WHEN 'usage_debit' THEN amount_pesewas < 0
            WHEN 'refund'      THEN amount_pesewas < 0
            ELSE true
        END
    ),

    -- A usage debit without its window cannot be audited, and a window on anything
    -- else is meaningless.
    CONSTRAINT ledger_entries_usage_has_a_window CHECK (
        (kind = 'usage_debit') = (period_start IS NOT NULL AND period_end IS NOT NULL)
    ),

    CONSTRAINT ledger_entries_window_ordered
        CHECK (period_end IS NULL OR period_end >= period_start),

    CONSTRAINT ledger_entries_adjustment_has_a_reason
        CHECK (kind <> 'adjustment' OR reason IS NOT NULL),

    CONSTRAINT ledger_entries_reversal_names_an_entry
        CHECK (kind <> 'reversal' OR reverses_entry_id IS NOT NULL)
);

-- Settling the same window twice is the billing bug a customer notices. The database
-- refuses it rather than the worker remembering not to.
CREATE UNIQUE INDEX ledger_entries_usage_window_key
    ON ledger_entries (wallet_id, period_start, period_end)
    WHERE kind = 'usage_debit';

-- One credit per payment, however many times the provider tells us about it.
CREATE UNIQUE INDEX ledger_entries_topup_key
    ON ledger_entries (top_up_id)
    WHERE kind = 'topup' AND top_up_id IS NOT NULL;

CREATE INDEX ledger_entries_wallet_idx ON ledger_entries (wallet_id, created_at DESC);

COMMENT ON TABLE ledger_entries IS
    'Append-only. The wallet balance is the sum of this table; correcting an entry means adding a reversal, never an UPDATE.';

-- --- spending limits ------------------------------------------------------------

CREATE TABLE budget_rules (
    id             uuid          PRIMARY KEY DEFAULT gen_random_uuid(),

    -- One per workspace. A second limit with a different action raises the question
    -- of which one wins, and that question has no good answer.
    workspace_id   uuid          NOT NULL UNIQUE REFERENCES workspaces (id) ON DELETE CASCADE,

    limit_pesewas  bigint        NOT NULL CHECK (limit_pesewas > 0),
    action         budget_action NOT NULL,

    notified_at    timestamptz,
    triggered_at   timestamptz,

    created_at     timestamptz   NOT NULL DEFAULT now(),
    updated_at     timestamptz   NOT NULL DEFAULT now()
);

CREATE TRIGGER budget_rules_set_updated_at BEFORE UPDATE ON budget_rules
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- --- isolation -------------------------------------------------------------------

ALTER TABLE top_ups ENABLE ROW LEVEL SECURITY;
CREATE POLICY top_ups_in_scope ON top_ups
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE ledger_entries ENABLE ROW LEVEL SECURITY;
CREATE POLICY ledger_entries_in_scope ON ledger_entries
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE budget_rules ENABLE ROW LEVEL SECURITY;
CREATE POLICY budget_rules_in_scope ON budget_rules
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

-- The application may read the ledger and may not write it. Written as a REVOKE
-- because 0001 grants the application role every privilege on every table created
-- after it — a GRANT SELECT here would read as a restriction while being a no-op.
REVOKE INSERT, UPDATE, DELETE ON ledger_entries FROM ryokai_app;

-- Nor may it move a wallet's balance. Crediting is the treasury's job, downstream of
-- a verified webhook; a compromised web tier must not be able to mint money.
REVOKE UPDATE ON wallets FROM ryokai_app;
GRANT UPDATE (low_balance_threshold_pesewas, updated_at) ON wallets TO ryokai_app;

-- It may start a payment and record what the provider said about it, and nothing else
-- on that row: not the amount, not the status.
REVOKE UPDATE ON top_ups FROM ryokai_app;
GRANT UPDATE (account_hint, updated_at) ON top_ups TO ryokai_app;
