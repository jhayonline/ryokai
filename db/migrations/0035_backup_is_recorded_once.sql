-- One row per backup per datastore, and only one.
--
-- A physical backup is of a cluster, not of a database: one object in storage covers
-- every customer sharing that cluster. Each of them gets a row pointing at it, which
-- is what makes retention a per-customer figure and what lets row-level security
-- answer "which backups are mine" without a join to anything operational.
--
-- The steward writes those rows by walking the operator's completed backups on every
-- pass, so without this index it would write them again every pass. The restore
-- screen would then offer the same moment a hundred times over, and retention would
-- have a hundred rows to expire for one object.

CREATE UNIQUE INDEX datastore_backups_once_per_datastore
    ON datastore_backups (datastore_id, object_key);

COMMENT ON INDEX datastore_backups_once_per_datastore IS
    'A backup is recorded once per datastore. The steward re-walks the operator''s backups every pass and relies on this rather than on remembering what it has seen.';
