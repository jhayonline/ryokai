-- The controller's part in a custom domain.
--
-- It looks for the proof, records what it found, and turns a verified name into an
-- Ingress rule and a certificate. Those are the same job it already does for an
-- environment's own hostname, which is why this is a grant rather than a component.
--
-- What it may write is the platform's observations about the world: whether the
-- record was there, when it last looked, and how the certificate is getting on. It
-- may not write the hostname, the token or which name is canonical — those are the
-- customer's, and a controller that could change them could point somebody's domain
-- somewhere they did not ask for.

GRANT SELECT ON hostnames TO ryokai_conductor;

GRANT UPDATE (
    verification, certificate, verified_at, last_checked_at, failure_reason, updated_at
) ON hostnames TO ryokai_conductor;

-- Not granted: INSERT or DELETE. A domain nobody claimed should not be able to
-- appear, and a claim should not vanish because a reconcile pass went wrong — the row
-- is what holds the name against every other workspace.

COMMENT ON COLUMN hostnames.last_checked_at IS
    'When the controller last looked for the TXT record. Written by the controller, read by the dashboard, and shown to the customer because "checked four minutes ago" is the difference between waiting and wondering.';
