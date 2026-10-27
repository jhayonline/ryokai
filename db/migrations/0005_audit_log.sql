-- The audit log: an immutable record of every privileged action.
--
-- Written for secret, domain, member, billing and deletion changes, and relied on
-- for support disputes and for any future compliance conversation with a payment
-- partner. Its value depends entirely on being trustworthy, so the application role
-- is permitted to append to it and nothing else.

CREATE TABLE audit_log_entries (
    id             uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id   uuid        NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,

    -- Null when the actor is the platform itself: a scheduled suspension, a
    -- reconciliation, a webhook from a payment provider.
    actor_user_id  uuid        REFERENCES users (id) ON DELETE SET NULL,

    -- Dotted and past tense: 'member.invited', 'secret.updated', 'wallet.topped_up'.
    action         text        NOT NULL CHECK (action ~ '^[a-z_]+\.[a-z_]+$'),

    subject_type   text        NOT NULL,
    subject_id     uuid,

    -- Secret values are redacted before they reach these columns. The audit log
    -- records that a secret changed, never what it changed to.
    before         jsonb,
    after          jsonb,

    ip_address     text,
    user_agent     text,

    -- No updated_at and no deleted_at: an entry that can be amended is not an audit
    -- log, it is a note.
    created_at     timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX audit_log_entries_workspace_idx
    ON audit_log_entries (workspace_id, created_at DESC);

CREATE INDEX audit_log_entries_subject_idx
    ON audit_log_entries (subject_type, subject_id, created_at DESC);

CREATE INDEX audit_log_entries_actor_idx
    ON audit_log_entries (actor_user_id, created_at DESC)
    WHERE actor_user_id IS NOT NULL;

-- Append-only in the strong sense: the application cannot rewrite history even if a
-- bug or a compromised handler tries to. Correcting a mistaken entry means appending
-- a correction, which is the behaviour an auditor expects anyway.
REVOKE UPDATE, DELETE ON audit_log_entries FROM ryokai_app;

COMMENT ON TABLE audit_log_entries IS
    'Append-only. The application role holds INSERT and SELECT only; UPDATE and DELETE are revoked.';
