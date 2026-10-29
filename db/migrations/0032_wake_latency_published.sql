-- The cold-start numbers the platform publishes.
--
-- The roadmap's promise for scale-to-zero is that the wake latency is published
-- rather than estimated, and a number on a marketing page has to come from the same
-- place as the number on the dashboard or one of them is a lie.
--
-- It is a table rather than a query because the aggregate crosses every workspace,
-- and the application role cannot see across workspaces by design: row-level security
-- is what stops one customer reading another's, and poking a hole in it to compute an
-- average would be a strange trade. So the warden — which already bypasses RLS to do
-- its job, and already owns every wake measurement — computes the aggregate and
-- writes the result here, with no workspace column and nothing tenant-specific left
-- in it. Anyone may read it; only the warden writes it.
--
-- The sample count is stored and meant to be shown. A p95 over six wakes is not a
-- statistic, and the honest way to publish an early number is next to how many
-- measurements it came from rather than on its own.

CREATE TABLE wake_latency_stats (
    -- The detected framework, or 'unknown' for an image whose framework was never
    -- determined. Not a foreign key: frameworks come from detection rather than from
    -- a table, and a stat row should outlive a rename.
    framework     text        PRIMARY KEY,

    measured      integer     NOT NULL,
    p50_ms        integer     NOT NULL,
    p95_ms        integer     NOT NULL,

    -- The window the figures cover, so a reader can tell a quiet fortnight from a
    -- busy afternoon.
    window_start  timestamptz NOT NULL,
    window_end    timestamptz NOT NULL,
    computed_at   timestamptz NOT NULL DEFAULT now(),

    CONSTRAINT wake_latency_stats_measured_positive CHECK (measured > 0),
    CONSTRAINT wake_latency_stats_percentiles_ordered CHECK (p95_ms >= p50_ms),
    CONSTRAINT wake_latency_stats_window_ordered CHECK (window_end > window_start)
);

COMMENT ON TABLE wake_latency_stats IS
    'Published per-framework cold-start figures, aggregated across every workspace by warden. No tenant data: a framework, a sample count, two percentiles and the window they cover.';

COMMENT ON COLUMN wake_latency_stats.measured IS
    'How many measured wakes the percentiles come from. Shown wherever they are, because a p95 over six wakes is not a statistic.';

-- Deliberately not row-level secured, and that is the point of the table: there is
-- nothing in it belonging to anybody. Published figures are public.
GRANT SELECT ON wake_latency_stats TO ryokai_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON wake_latency_stats TO ryokai_warden;
