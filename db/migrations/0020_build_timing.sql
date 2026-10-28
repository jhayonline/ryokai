-- When the build Job actually ran.
--
-- `started_at` is stamped when the builder claims a deployment and `finished_at` when
-- the whole attempt reaches live or failed — which is after the release step has
-- waited up to five minutes for a revision to pass its readiness probe. Billing that
-- span as build minutes would charge a customer for the platform waiting, about
-- fifteen pesewas a deploy, which is small, indefensible and exactly the kind of
-- thing a prepaid customer finds on their own.
--
-- So the builder records the Job's own window, and that is what the meter counts.

ALTER TABLE deployments
    ADD COLUMN build_started_at  timestamptz,
    ADD COLUMN build_finished_at timestamptz;

COMMENT ON COLUMN deployments.build_started_at IS
    'When the build Job was created. Distinct from started_at, which is when the deployment was claimed.';

COMMENT ON COLUMN deployments.build_finished_at IS
    'When the build Job stopped, successfully or not. Build minutes are metered on [build_started_at, build_finished_at] so a customer is not charged for the release step waiting on a readiness probe.';

-- A build that finished before it started would quietly produce a negative span,
-- which generate_series answers with no rows — a build billed as zero minutes rather
-- than a loud failure.
ALTER TABLE deployments ADD CONSTRAINT deployments_build_window_ordered
    CHECK (build_finished_at IS NULL OR build_started_at IS NOT NULL);

ALTER TABLE deployments ADD CONSTRAINT deployments_build_window_forward
    CHECK (build_finished_at IS NULL OR build_started_at IS NULL
           OR build_finished_at >= build_started_at);

-- The builder already holds UPDATE on deployments, so no new grant. The meter reads
-- these columns through its existing SELECT.
