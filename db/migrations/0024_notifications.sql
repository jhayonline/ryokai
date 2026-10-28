-- Things the platform needs to tell a customer, waiting to be sent.
--
-- An outbox rather than a direct send, for two reasons. The treasury decides when a
-- wallet is running dry, and it runs with no mail credentials and no network egress
-- to a provider — keeping it that way is worth a table. And a notification that was
-- decided but not delivered is then a row somebody can look at, rather than a log
-- line about an exception.
--
-- Email and SMS are both channels here. SMS is not optional in this market: a
-- developer whose application stopped at midnight is reachable by text and not by an
-- inbox they will open on Monday.

CREATE TYPE notification_channel AS ENUM ('email', 'sms');

CREATE TABLE notifications (
    id            uuid                 PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id  uuid                 NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,

    -- Dotted and specific: 'wallet.low_balance', 'wallet.exhausted',
    -- 'budget.limit_reached', 'wallet.credited'. The sender picks the wording; the
    -- producer states the fact.
    kind          text                 NOT NULL,
    channel       notification_channel NOT NULL,

    -- Everything the wording needs, so the sender does not have to re-derive a
    -- balance that has since moved on.
    payload       jsonb                NOT NULL DEFAULT '{}'::jsonb,

    created_at    timestamptz          NOT NULL DEFAULT now(),
    sent_at       timestamptz,
    failed_at     timestamptz,
    failure_reason text,

    CONSTRAINT notifications_not_both_outcomes
        CHECK (sent_at IS NULL OR failed_at IS NULL),
    CONSTRAINT notifications_failure_has_a_reason
        CHECK (failed_at IS NULL OR failure_reason IS NOT NULL)
);

CREATE INDEX notifications_unsent_idx ON notifications (created_at)
    WHERE sent_at IS NULL AND failed_at IS NULL;

CREATE INDEX notifications_workspace_idx ON notifications (workspace_id, created_at DESC);

ALTER TABLE notifications ENABLE ROW LEVEL SECURITY;

-- Scoped like everything else a customer can see, so a workspace can read its own
-- notification history and nobody else's.
CREATE POLICY notifications_in_scope ON notifications
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

-- The sender marks them sent; it does not invent them. Written as a REVOKE because
-- 0001 grants the application role everything on every later table.
REVOKE INSERT, DELETE ON notifications FROM ryokai_app;
REVOKE UPDATE ON notifications FROM ryokai_app;
GRANT UPDATE (sent_at, failed_at, failure_reason) ON notifications TO ryokai_app;

-- The treasury decides. It cannot send, and it cannot unsay.
GRANT SELECT, INSERT ON notifications TO ryokai_treasury;

COMMENT ON TABLE notifications IS
    'An outbox. The treasury appends what needs saying; the web tier, which holds the mail credentials, sends it.';
