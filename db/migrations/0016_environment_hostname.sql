-- Where an environment is served.
--
-- Written by the controller rather than computed wherever it is needed. The hostname
-- is derived — truncated slugs plus a digest of the environment id — and deriving it
-- twice, once in Rust for the Ingress and once in TypeScript for the dashboard, is
-- two implementations of one rule that would eventually disagree. Then the dashboard
-- shows a URL that nothing answers on, which is a worse bug than it sounds: the
-- customer concludes the deploy failed.

ALTER TABLE environments ADD COLUMN hostname text NOT NULL DEFAULT '';

COMMENT ON COLUMN environments.hostname IS
    'Derived and written by the controller, so the dashboard and the Ingress cannot disagree. Empty until first reconciled.';

-- Added to the controller's existing column-scoped grant.
GRANT UPDATE (hostname) ON environments TO ryokai_conductor;
