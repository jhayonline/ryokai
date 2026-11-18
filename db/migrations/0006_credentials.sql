-- Credentials, sessions and single-use tokens.
--
-- None of this appears in the shared domain contract: a password hash, a token hash and a
-- revocation reason are database concerns that must never cross the API boundary, so
-- they have no place in a contract describing what does.

CREATE TYPE session_revocation_reason AS ENUM (
    'signed_out',
    'password_changed',
    'membership_removed',
    'refresh_token_reuse',  -- the same refresh token presented twice: assume theft
    'administrative'
);

-- Split from users so a profile read cannot accidentally select a password hash.
-- A JOIN is required to reach it, which makes reaching it deliberate.
CREATE TABLE user_credentials (
    user_id             uuid        PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,

    -- bcrypt. Passwords are low-entropy and chosen by humans, so the hash must be
    -- deliberately slow.
    password_hash       text        NOT NULL,

    password_changed_at timestamptz NOT NULL DEFAULT now(),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);

CREATE TRIGGER user_credentials_set_updated_at BEFORE UPDATE ON user_credentials
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

CREATE TABLE sessions (
    id              uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    user_agent      text,
    ip_address      text,
    created_at      timestamptz NOT NULL DEFAULT now(),
    last_used_at    timestamptz NOT NULL DEFAULT now(),
    revoked_at      timestamptz,
    revoked_reason  session_revocation_reason,

    CONSTRAINT sessions_revocation_complete
        CHECK ((revoked_at IS NULL) = (revoked_reason IS NULL))
);

CREATE INDEX sessions_user_idx ON sessions (user_id, created_at DESC);
CREATE INDEX sessions_live_idx ON sessions (id) WHERE revoked_at IS NULL;

-- Refresh tokens rotate: every use issues a replacement and consumes the presented
-- one. A consumed token presented again means two parties hold the same token, which
-- means it leaked — so the whole session is revoked rather than the request merely
-- refused. `replaced_by_id` preserves the chain, which is what makes the theft
-- visible after the fact.
CREATE TABLE refresh_tokens (
    id             uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    session_id     uuid        NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,

    -- SHA-256 of the token, not the token. These are high-entropy random values, so a
    -- fast hash is the right choice here: there is nothing to brute-force, and the
    -- lookup is on the hot path of every token refresh.
    token_hash     bytea       NOT NULL UNIQUE,

    issued_at      timestamptz NOT NULL DEFAULT now(),
    expires_at     timestamptz NOT NULL,
    consumed_at    timestamptz,
    replaced_by_id uuid        REFERENCES refresh_tokens (id) ON DELETE SET NULL,

    CONSTRAINT refresh_tokens_expiry_after_issue CHECK (expires_at > issued_at)
);

CREATE INDEX refresh_tokens_session_idx ON refresh_tokens (session_id, issued_at DESC);

-- Single-use tokens for email verification and password reset. Same shape, separate
-- tables: they expire on different schedules and one must not be redeemable at the
-- other's endpoint.
CREATE TABLE email_verification_tokens (
    id          uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash  bytea       NOT NULL UNIQUE,
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX email_verification_tokens_user_idx ON email_verification_tokens (user_id);

CREATE TABLE password_reset_tokens (
    id          uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     uuid        NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    token_hash  bytea       NOT NULL UNIQUE,
    expires_at  timestamptz NOT NULL,
    consumed_at timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),

    -- Set when the reset is redeemed, so a support conversation can establish where
    -- a password change came from.
    redeemed_ip text
);

CREATE INDEX password_reset_tokens_user_idx ON password_reset_tokens (user_id);
