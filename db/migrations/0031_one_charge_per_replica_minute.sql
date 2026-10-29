-- One charge per replica minute, whatever the minute is called.
--
-- Uniqueness was per (subject, resource, minute), which is right while a subject can
-- only ever be billed as one thing. A replica minute can now be billed as process
-- compute or as reserved capacity depending on whether the customer bought warmth,
-- and the moment they buy it the meter's re-scan overlap writes the same minutes
-- again under the new name. Nothing rejects it: the existing index sees a different
-- resource and lets it through. The customer pays twice for one pod for every minute
-- inside the overlap, and on a cold watermark for every minute inside the lookback.
--
-- A minute of one pod is one charge. That is a fact about the pod, not about the
-- label, so it belongs in an index rather than in the meter's judgement.
--
-- It also settles what happens to history when somebody buys always-warm: the first
-- label to reach a minute keeps it. Last week's compute does not become last week's
-- reserved capacity because of a decision made today.

CREATE UNIQUE INDEX usage_ticks_one_charge_per_replica_minute
    ON usage_ticks (subject_id, minute_start)
    WHERE subject_kind = 'replica';

COMMENT ON INDEX usage_ticks_one_charge_per_replica_minute IS
    'A minute of one replica is charged once, under whichever resource claimed it first. Without this, buying reserved capacity rebills every minute the meter re-scans.';
