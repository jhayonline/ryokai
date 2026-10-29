-- Preview environments, and what a pull request event has to carry to make one.
--
-- A preview is an ordinary environment with a different lifecycle: it is created by a
-- pull request opening and removed by it closing. Everything else about it — the
-- revision chain, the secrets, the sleep rules, the bill — is the same machinery,
-- which is the payoff of putting the deployable unit below the repository rather than
-- at it.
--
-- The pull request number lives on the environment because teardown has to find it
-- again three weeks later from nothing but a webhook, and because two pull requests
-- against one project must not collide.

ALTER TABLE git_events
    -- Which pull request, and what happened to it. Null for a push, which is the
    -- event this table was built for.
    ADD COLUMN pull_request_number integer,
    ADD COLUMN action             text NOT NULL DEFAULT '',

    -- Whether the branch came from a fork.
    --
    -- The reason this is recorded rather than decided later: a fork's branch is code
    -- somebody outside the workspace wrote, and building it would run their build
    -- script with this workspace's secrets. That is how preview environments become a
    -- way to read other people's credentials, and it has happened to platforms larger
    -- than this one.
    ADD COLUMN from_fork          boolean NOT NULL DEFAULT false;

ALTER TABLE environments
    ADD COLUMN source_pull_request integer;

COMMENT ON COLUMN environments.source_pull_request IS
    'The pull request this preview belongs to. Null for every other kind of environment. Teardown finds the environment by it, weeks later, from nothing but a webhook.';

-- One preview per pull request per project, among the living. Two environments for
-- one pull request would both deploy on every push and both bill.
CREATE UNIQUE INDEX environments_one_preview_per_pull_request
    ON environments (project_id, source_pull_request)
    WHERE kind = 'preview' AND deleted_at IS NULL;

-- A preview knows which pull request it is for; nothing else does.
ALTER TABLE environments
    ADD CONSTRAINT environments_pull_request_is_a_preview
    CHECK (source_pull_request IS NULL OR kind = 'preview');

-- The build worker creates and removes previews, because matching a pull request to a
-- project is a read across every workspace and the application's role must never be
-- able to do that. It is the same reasoning that put push handling there.
GRANT INSERT ON environments TO ryokai_forge;
GRANT UPDATE (deleted_at, updated_at) ON environments TO ryokai_forge;
GRANT SELECT (pull_request_number, action, from_fork) ON git_events TO ryokai_forge;
