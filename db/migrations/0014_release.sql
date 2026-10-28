-- The hand-off from a built image to a running revision.
--
-- The builder works out the shape of the application — which processes, what command,
-- what size — at the same time as it works out how to build it, because both come
-- from the same inspection of the repository. It records that as a runtime profile
-- and points the deployment at it.
--
-- A profile, like an artifact, is inert: it describes a shape nothing is running. The
-- release step is what binds the two into a revision, and that remains a separate
-- role with a separate grant.

ALTER TABLE deployments ADD COLUMN runtime_profile_id uuid;

ALTER TABLE deployments ADD CONSTRAINT deployments_runtime_profile_fk
    FOREIGN KEY (runtime_profile_id, workspace_id)
    REFERENCES runtime_profiles (id, workspace_id);

COMMENT ON COLUMN deployments.runtime_profile_id IS
    'The shape detection worked out. Snapshotted into the revision at release.';

-- The builder may now create the shape it detected. Still inert without a revision,
-- which it cannot create.
GRANT INSERT ON runtime_profiles TO ryokai_forge;
GRANT INSERT ON process_specs TO ryokai_forge;
