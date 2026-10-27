-- Row-level security: the tenant boundary, enforced by the database.
--
-- The application already scopes its queries by workspace. This exists because that
-- is not enough: a single forgotten WHERE clause in one handler, once, exposes one
-- customer's data to another. With these policies in place, the same mistake returns
-- no rows instead.
--
-- The scope comes from two session variables the API sets per request:
--
--   ryokai.workspace_id  the workspace being acted on
--   ryokai.user_id       the authenticated user
--
-- Both read as NULL when unset, and every comparison against NULL is NULL, so a
-- request that forgets to establish its scope sees nothing. Failing closed is the
-- whole point.

CREATE FUNCTION current_user_id() RETURNS uuid
LANGUAGE sql STABLE AS $$
    SELECT nullif(current_setting('ryokai.user_id', true), '')::uuid
$$;

COMMENT ON FUNCTION current_user_id() IS
    'Authenticated user for row-level security. NULL when unset, so policies fail closed.';

-- --- workspaces --------------------------------------------------------------

ALTER TABLE workspaces ENABLE ROW LEVEL SECURITY;

CREATE POLICY workspaces_in_scope ON workspaces
    FOR ALL
    USING (id = current_workspace_id())
    WITH CHECK (id = current_workspace_id());

-- A user must be able to list the workspaces they belong to before choosing one,
-- which happens before any workspace scope exists. Read-only by design.
CREATE POLICY workspaces_own_membership ON workspaces
    FOR SELECT
    USING (EXISTS (
        SELECT 1 FROM members m
        WHERE m.workspace_id = workspaces.id
          AND m.user_id = current_user_id()
    ));

-- Signing up creates the first workspace, with no scope yet established. Permitted
-- only while unscoped: a request already acting for one workspace has no business
-- creating another.
CREATE POLICY workspaces_create_when_unscoped ON workspaces
    FOR INSERT
    WITH CHECK (current_workspace_id() IS NULL AND current_user_id() IS NOT NULL);

-- --- members -----------------------------------------------------------------

ALTER TABLE members ENABLE ROW LEVEL SECURITY;

CREATE POLICY members_in_scope ON members
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

-- A user can always see their own memberships. Read-only: writing a membership is a
-- workspace-scoped action, so it goes through the policy above.
CREATE POLICY members_own ON members
    FOR SELECT
    USING (user_id = current_user_id());

-- --- everything else ---------------------------------------------------------
--
-- Every remaining tenant table carries workspace_id, so the policy is one column
-- comparison. That is why the column is denormalised onto git_sources and
-- environments rather than reached through a join: a policy that subqueries another
-- table under its own policy is both slower and far harder to reason about.

ALTER TABLE wallets ENABLE ROW LEVEL SECURITY;
CREATE POLICY wallets_in_scope ON wallets
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE projects ENABLE ROW LEVEL SECURITY;
CREATE POLICY projects_in_scope ON projects
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE git_sources ENABLE ROW LEVEL SECURITY;
CREATE POLICY git_sources_in_scope ON git_sources
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE environments ENABLE ROW LEVEL SECURITY;
CREATE POLICY environments_in_scope ON environments
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

ALTER TABLE audit_log_entries ENABLE ROW LEVEL SECURITY;
CREATE POLICY audit_log_entries_in_scope ON audit_log_entries
    FOR ALL
    USING (workspace_id = current_workspace_id())
    WITH CHECK (workspace_id = current_workspace_id());

-- Note on the owner role: Postgres exempts a table's owner from its policies unless
-- FORCE ROW LEVEL SECURITY is set. That exemption is deliberate here — migrations and
-- maintenance run as the owner and must be able to see everything. The application
-- connects as ryokai_app, which owns nothing and holds NOBYPASSRLS, so the policies
-- above apply to every request the platform serves. The test suite connects as
-- ryokai_app for exactly this reason: proving the policies work as the owner would
-- prove nothing.
