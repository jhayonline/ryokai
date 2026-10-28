-- Verified payment webhooks, waiting to be settled.
--
-- The same shape as git_events, for the same reason. The webhook endpoint is public,
-- so its job is deliberately tiny: verify the signature and write the delivery down.
-- It does not credit anything, because the application role cannot move money — and
-- that is the property which makes a public endpoint safe to expose at all. An
-- unverified top-up webhook is a free-money endpoint for anyone who finds the URL,
-- and it is the most exploited gap in homegrown billing systems.
--
-- The treasury picks these up and settles them. Recording the raw payload means a
-- dispute six months from now is answerable with what the provider actually sent,
-- rather than with what we concluded from it.

CREATE TABLE payment_events (
    id                 uuid        PRIMARY KEY DEFAULT gen_random_uuid(),

    provider           text        NOT NULL,

    -- The provider's own id for the delivery. Unique, so a redelivery cannot settle
    -- twice: providers retry, including on our own 500s.
    delivery_id        text        NOT NULL,

    event_name         text        NOT NULL,

    -- The transaction this is about. Matched to top_ups.provider_reference.
    provider_reference text        NOT NULL,

    -- What the provider says happened, in their vocabulary. Mapped to a topup_status
    -- by the treasury rather than here, so an unknown value is a decision with a log
    -- line rather than a failed insert on a webhook we must answer 200 to.
    provider_status    text        NOT NULL,

    amount_pesewas     bigint      NOT NULL CHECK (amount_pesewas >= 0),
    fee_pesewas        bigint      NOT NULL DEFAULT 0 CHECK (fee_pesewas >= 0),
    channel            text        NOT NULL DEFAULT '',
    account_hint       text,

    -- Exactly what arrived, for the dispute rather than for the code.
    payload            jsonb       NOT NULL,

    received_at        timestamptz NOT NULL DEFAULT now(),
    processed_at       timestamptz,

    -- What the treasury decided, so "the provider says they paid and nothing
    -- happened" is answerable: 'credited', 'already_settled', 'no_such_top_up',
    -- 'amount_mismatch', 'failed', 'ignored'.
    outcome            text,

    CONSTRAINT payment_events_delivery_key UNIQUE (provider, delivery_id)
);

CREATE INDEX payment_events_unprocessed_idx ON payment_events (received_at)
    WHERE processed_at IS NULL;

CREATE INDEX payment_events_reference_idx ON payment_events (provider, provider_reference);

-- Not tenant-scoped and deliberately not under row-level security: at the moment one
-- of these is written, the workspace it belongs to is exactly what has not been
-- established yet. The application role can only append — it cannot read these back,
-- so a bug in a request handler cannot enumerate other customers' payments.
GRANT INSERT ON payment_events TO ryokai_app;
REVOKE SELECT, UPDATE, DELETE ON payment_events FROM ryokai_app;

GRANT SELECT, UPDATE ON payment_events TO ryokai_treasury;

-- Starting a payment is the web tier's job: a person pressed a button.
GRANT INSERT ON top_ups TO ryokai_app;

COMMENT ON TABLE payment_events IS
    'Signature-verified webhook deliveries. The web tier appends; the treasury settles them. The raw payload is kept for disputes.';
