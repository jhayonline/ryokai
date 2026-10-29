-- Why this environment will not sleep.
--
-- The rule lives in the warden, as one function with a named reason for every
-- refusal. The dashboard has to show that reason before a customer deploys — "not
-- eligible" on its own invites a support ticket — and re-implementing the rule in
-- TypeScript to do so would give two answers that drift apart.
--
-- So the warden writes its own verdict here and the web tier reads it. One rule, one
-- place, and the column is only ever an echo of it.

ALTER TABLE environments
    ADD COLUMN sleep_blocker sleep_blocker NOT NULL DEFAULT 'profile_disabled';

COMMENT ON COLUMN environments.sleep_blocker IS
    'The warden''s verdict on whether this environment may sleep, and why not when it may not. Written by warden, read by the dashboard; never decided here.';

GRANT UPDATE (sleep_blocker) ON environments TO ryokai_warden;
