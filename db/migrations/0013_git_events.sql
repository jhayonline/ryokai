-- Verified webhook deliveries, waiting to be matched to environments.
--
-- The webhook endpoint is public, so its job is deliberately tiny: check the
-- signature and write the event down. It does not look up which environments a push
-- affects, because that is a read across every workspace, and the application's role
-- must never be able to do that — the whole point of row-level security is that a bug
-- in a request handler cannot see another tenant's rows.
--
-- The builder, which already reads across workspaces by design, picks these up and
-- queues the deployments. Recording them in a table rather than a queue also means a
-- delivery survives a restart, and that "GitHub says it delivered, nothing happened"
-- is answerable.

CREATE TABLE git_events (
    id              uuid        PRIMARY KEY DEFAULT gen_random_uuid(),

    provider        git_provider NOT NULL DEFAULT 'github',
    event_name      text        NOT NULL,

    -- GitHub's delivery id. Unique, so a redelivery of the same event cannot queue a
    -- second build — GitHub retries, and it retries on our own 500s.
    delivery_id     text        NOT NULL,

    installation_id text        NOT NULL,
    repository_id   text        NOT NULL,
    full_name       text        NOT NULL,
    branch          text        NOT NULL DEFAULT '',
    commit_sha      text        NOT NULL DEFAULT '',
    commit_message  text        NOT NULL DEFAULT '',

    received_at     timestamptz NOT NULL DEFAULT now(),
    processed_at    timestamptz,

    -- What the matcher decided, so an unexplained non-deploy is answerable: 'queued',
    -- 'no_environment', 'branch_not_deployed', 'ignored'.
    outcome         text,

    CONSTRAINT git_events_delivery_key UNIQUE (provider, delivery_id),
    CONSTRAINT git_events_commit_shape
        CHECK (commit_sha = '' OR commit_sha ~ '^[0-9a-f]{40}$')
);

CREATE INDEX git_events_unprocessed_idx ON git_events (received_at)
    WHERE processed_at IS NULL;

-- Not tenant-scoped, and deliberately not under row-level security: at the moment one
-- of these is written, which workspace it belongs to is exactly what is not yet known.
-- The application role can only append.
GRANT INSERT ON git_events TO ryokai_app;
REVOKE SELECT, UPDATE, DELETE ON git_events FROM ryokai_app;

GRANT SELECT, UPDATE ON git_events TO ryokai_forge;

-- The builder queues the deployments a push implies. It still cannot create a
-- revision, so this does not let it put anything into production.
GRANT INSERT ON deployments TO ryokai_forge;

COMMENT ON TABLE git_events IS
    'Verified webhook deliveries. The web tier appends; the builder matches them to environments.';
