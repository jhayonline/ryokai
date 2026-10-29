-- Custom domains: a customer's own name, pointed at one environment.
--
-- Its own table rather than a column on the environment, because an environment can
-- serve several names — an apex and its `www` at the very least — and because each
-- one carries its own proof of ownership and its own certificate, which succeed and
-- fail independently and for different reasons.
--
-- Two state machines, deliberately kept apart. Verification is the customer's
-- registrar; issuance is the certificate authority reaching the name. Collapsing them
-- into one status would leave a customer staring at "failed" with no way to tell
-- whose problem it is, which is the single most common complaint about custom domains
-- on every platform that does this.

CREATE TYPE verification_status AS ENUM ('pending', 'verified', 'failed');

CREATE TYPE certificate_status AS ENUM ('none', 'issuing', 'issued', 'failed');

CREATE TABLE hostnames (
    id                 uuid                PRIMARY KEY DEFAULT gen_random_uuid(),
    workspace_id       uuid                NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    environment_id     uuid                NOT NULL,

    -- Lowercased, no trailing dot, no scheme, no port. The check is deliberately
    -- strict: this string becomes an Ingress rule and a certificate subject, and a
    -- name the API server rejects at reconcile time is a failure the customer sees
    -- minutes later with no idea which character caused it.
    hostname           text                NOT NULL
        CHECK (hostname ~ '^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+$')
        CHECK (length(hostname) <= 253),

    -- Generated once, never rotated. A customer who adds the record slowly — and a
    -- registrar that takes a day — must not find the value has changed underneath
    -- them.
    verification_token text                NOT NULL,

    verification       verification_status NOT NULL DEFAULT 'pending',
    certificate        certificate_status  NOT NULL DEFAULT 'none',

    -- One canonical name per environment; the rest redirect to it. Without this an
    -- application served on both an apex and a `www` is two sites to search engines
    -- and two cookie origins to a browser.
    "primary"          boolean             NOT NULL DEFAULT false,

    verified_at        timestamptz,
    -- Shown to the customer. "Checked four minutes ago" is the difference between
    -- waiting and wondering, and wondering is what produces a support ticket.
    last_checked_at    timestamptz,
    failure_reason     text,

    created_at         timestamptz         NOT NULL DEFAULT now(),
    updated_at         timestamptz         NOT NULL DEFAULT now(),
    deleted_at         timestamptz,

    CONSTRAINT hostnames_environment_fk
        FOREIGN KEY (environment_id, workspace_id)
        REFERENCES environments (id, workspace_id) ON DELETE CASCADE,

    CONSTRAINT hostnames_verified_has_a_time
        CHECK ((verification = 'verified') <= (verified_at IS NOT NULL)),

    -- A certificate is never asked for before ownership is proved. Otherwise a
    -- customer could point any name at the platform and have it answer for a domain
    -- they do not own.
    CONSTRAINT hostnames_certificate_follows_verification
        CHECK (certificate = 'none' OR verification = 'verified')
);

-- Globally unique among the living, across every workspace. Two environments cannot
-- serve the same name, and a claim released by deletion is available again — a
-- customer who removes a domain and re-adds it should not be told it is taken by
-- themselves.
CREATE UNIQUE INDEX hostnames_one_live_claim
    ON hostnames (hostname)
    WHERE deleted_at IS NULL;

-- One canonical name per environment.
CREATE UNIQUE INDEX hostnames_one_primary_per_environment
    ON hostnames (environment_id)
    WHERE "primary" AND deleted_at IS NULL;

CREATE INDEX hostnames_environment_idx
    ON hostnames (environment_id)
    WHERE deleted_at IS NULL;

-- What the verifier walks: the ones still waiting, oldest check first, so a hostname
-- added an hour ago is looked at before one added a minute ago.
CREATE INDEX hostnames_awaiting_idx
    ON hostnames (last_checked_at NULLS FIRST)
    WHERE verification = 'pending' AND deleted_at IS NULL;

COMMENT ON TABLE hostnames IS
    'A customer''s own domain claimed for one environment, with its proof of ownership and its certificate tracked separately because they fail for different reasons.';

COMMENT ON COLUMN hostnames.verification_token IS
    'The TXT value at _ryokai-challenge. Generated once and never rotated, so a slow registrar cannot invalidate a record the customer has already added.';

ALTER TABLE hostnames ENABLE ROW LEVEL SECURITY;

-- The web tier may claim a name and give it up. It may not declare one verified, and
-- it may not say a certificate was issued: both are things the platform observes
-- about the world, and a dashboard that could assert them could make the controller
-- serve a name nobody proved they owned.
CREATE POLICY hostnames_in_scope ON hostnames
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (
        workspace_id = current_workspace_id()
        AND verification IN ('pending', 'failed')
        AND certificate = 'none'
    );
