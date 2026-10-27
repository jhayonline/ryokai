-- The prepaid wallet. One per workspace.
--
-- Amounts are integer pesewas throughout. There is no floating point anywhere in
-- the money path, in any language, at any layer.

CREATE TABLE wallets (
    id          uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id uuid       NOT NULL UNIQUE REFERENCES workspaces (id) ON DELETE CASCADE,
    currency    text        NOT NULL DEFAULT 'GHS',

    -- A cached rollup of the ledger, not the authority. The ledger is the authority,
    -- and a scheduled job recomputes this from it and alerts on any difference.
    balance_pesewas bigint  NOT NULL DEFAULT 0,

    -- Notify at or below this balance. Customer-configurable; the default is a
    -- placeholder until pricing is set, and the API owns the real default.
    low_balance_threshold_pesewas bigint NOT NULL DEFAULT 0
        CHECK (low_balance_threshold_pesewas >= 0),

    balance_reconciled_at timestamptz,

    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT wallets_currency_shape CHECK (currency ~ '^[A-Z]{3}$')
);

CREATE TRIGGER wallets_set_updated_at BEFORE UPDATE ON wallets
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- balance_pesewas is deliberately not constrained to be non-negative. A workspace
-- can legitimately go slightly below zero: usage accrues by the minute and a
-- suspension takes effect after the minute that crossed the line. Forbidding it here
-- would mean either losing that accrual or failing the write that records it, and
-- both are worse than carrying a small negative balance until the next top-up.
COMMENT ON COLUMN wallets.balance_pesewas IS
    'Integer pesewas. May go slightly negative: the minute of usage that crosses zero is still owed.';
