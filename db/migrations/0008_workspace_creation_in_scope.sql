-- Removes the "create a workspace while unscoped" policy.
--
-- 0007 allowed an insert into workspaces when no workspace scope was set, on the
-- assumption that signing up has no workspace to scope to yet. In practice that
-- policy could not satisfy `INSERT ... RETURNING`: under row-level security the new
-- row must also be visible through a SELECT policy to be returned, and a
-- just-created workspace matches neither `workspaces_in_scope` (no scope) nor
-- `workspaces_own_membership` (no membership yet). The insert succeeded and reading
-- it back failed.
--
-- The application now generates the workspace id, sets scope to it, and then
-- inserts — so the row is created and read back through `workspaces_in_scope` like
-- every other write. That leaves no path which inserts a workspace while unscoped,
-- which is a smaller surface than the one this policy opened.

DROP POLICY workspaces_create_when_unscoped ON workspaces;

COMMENT ON POLICY workspaces_in_scope ON workspaces IS
    'The only write path. Workspace creation sets scope to a client-generated id first, so creating and reading back a new workspace goes through this policy like any other write.';
