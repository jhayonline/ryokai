-- Always-warm, bought on purpose.
--
-- A replica floor above zero already keeps a process warm, so this column carries no
-- mechanical weight the floor does not. What it carries is intent, and intent is what
-- the bill and the dashboard need.
--
-- Without it the platform cannot tell a customer who paid to never be cold from one
-- whose floor happens to sit at two because they wanted the throughput. Both are
-- awake and both are charged, but only the first bought warmth, and only the first
-- should see it on the bill as the thing they bought. The warden's refusal to sleep
-- reads differently too: "always-warm" is an answer a customer recognises, and
-- "replica floor" is one they have to go and look up.

ALTER TABLE process_specs
    ADD COLUMN reserved boolean NOT NULL DEFAULT false;

COMMENT ON COLUMN process_specs.reserved IS
    'Whether the customer bought an always-warm floor for this process. Billed as reserved_capacity rather than process_compute at the same per-shape rate: the same money, named so the bill can answer what the warmth cost.';

-- A reserved process is held warm, so a floor of zero would contradict the purchase.
ALTER TABLE process_specs
    ADD CONSTRAINT process_specs_reserved_is_warm
    CHECK (NOT reserved OR replica_floor > 0);

GRANT SELECT (reserved) ON process_specs TO ryokai_warden, ryokai_meter;
