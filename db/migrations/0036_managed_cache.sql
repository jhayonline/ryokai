-- A cache is not a database.
--
-- Both are provisioned the same way, priced the same way and held on the same nodes,
-- so one resource for the pair would have been simpler. It would also have put a line
-- on the invoice reading "database" next to a Valkey instance, which is an invoice
-- nobody can check against what they actually asked for.
--
-- This is the same mistake reserved capacity was making until it was given a resource
-- of its own: the money is right either way, and the bill is only useful if the words
-- on it are true.

ALTER TYPE billable_resource ADD VALUE IF NOT EXISTS 'managed_cache';
