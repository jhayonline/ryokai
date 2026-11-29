//! Projects: listing them, and creating one from a GitHub repository.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};

use serde_json::json;

use super::{
    GithubProblem, Refused, RequestContext,
    accounts::FieldError,
    audit::{self, AuditAction, AuditEntry},
    github::live_installation,
    slug,
    workspaces::role_in,
};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
    integrations::github::{Github, GithubError},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSummary {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: DateTimeWithTimeZone,
    /// The newest captured picture of its production environment, if any.
    pub preview_id: Option<Uuid>,
    /// The production environment's status (`running`, `sleeping`, `failed`, …).
    pub environment_status: Option<String>,
    /// Empty until the controller has given it an address.
    pub hostname: Option<String>,
    pub branch: Option<String>,
    pub repository: Option<String>,
    /// The most recent deployment of production, whatever its outcome.
    pub last_deployment: Option<LastDeployment>,
}

/// The newest deployment of a project's production environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastDeployment {
    pub id: Uuid,
    pub status: String,
    pub commit: String,
    pub message: String,
    pub queued_at: DateTimeWithTimeZone,
}

/// The workspace's live projects, by name. Soft-deleted projects are left out.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Vec<ProjectSummary>, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::ProjectView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT p.id, p.name, p.slug, p.created_at, picture.id AS preview_id,
                    e.status::text AS environment_status, e.hostname, e.branch,
                    g.repository_full_name,
                    last.id AS last_id, last.status AS last_status, last.source_commit,
                    last.source_message, last.queued_at AS last_queued_at
             FROM projects p
             LEFT JOIN environments e ON e.project_id = p.id
                  AND e.kind = 'production' AND e.deleted_at IS NULL
             LEFT JOIN git_sources g ON g.project_id = p.id
             LEFT JOIN LATERAL (
                 SELECT d.id, d.status::text AS status, d.source_commit, d.source_message,
                        d.queued_at
                 FROM deployments d
                 WHERE d.environment_id = e.id
                 ORDER BY d.queued_at DESC, d.id DESC
                 LIMIT 1
             ) last ON true
             LEFT JOIN LATERAL (
                 SELECT sp.id FROM environments e
                 JOIN site_previews sp ON sp.environment_id = e.id AND sp.status = 'captured'
                 WHERE e.project_id = p.id AND e.kind = 'production' AND e.deleted_at IS NULL
                 ORDER BY sp.captured_at DESC
                 LIMIT 1
             ) picture ON true
             WHERE p.workspace_id = $1 AND p.deleted_at IS NULL
             ORDER BY lower(p.name), p.slug",
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let projects = rows
        .iter()
        .map(|row| {
            Ok(ProjectSummary {
                id: row.try_get("", "id")?,
                name: row.try_get("", "name")?,
                slug: row.try_get("", "slug")?,
                created_at: row.try_get("", "created_at")?,
                preview_id: row.try_get("", "preview_id")?,
                environment_status: row.try_get("", "environment_status")?,
                hostname: row
                    .try_get::<Option<String>>("", "hostname")?
                    .filter(|host| !host.is_empty()),
                branch: row.try_get("", "branch")?,
                repository: row.try_get("", "repository_full_name")?,
                last_deployment: match row.try_get::<Option<Uuid>>("", "last_id")? {
                    Some(id) => Some(LastDeployment {
                        id,
                        status: row.try_get("", "last_status")?,
                        commit: row.try_get("", "source_commit")?,
                        message: row.try_get("", "source_message")?,
                        queued_at: row.try_get("", "last_queued_at")?,
                    }),
                    None => None,
                },
            })
        })
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(projects))
}

/// What a person chose on the New project page.
#[derive(Clone, Debug)]
pub struct ConnectInput {
    pub installation_id: String,
    pub repository_id: String,
    /// Empty means the repository's default branch.
    pub branch: String,
    /// Where the app lives inside the repository. Empty means the root.
    pub root_directory: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectedProject {
    pub project_id: Uuid,
    pub project_slug: String,
    pub environment_id: Uuid,
    pub deployment_id: Uuid,
}

const BRANCH_MAX: usize = 200;
const ROOT_MAX: usize = 200;

/// Creates a project from a repository: the project, its git source, its production
/// environment and its first deployment, which `forge` then claims and builds.
///
/// Nothing in the request is trusted about the repository. It is looked up through
/// the installation, which must belong to this workspace, and its name and default
/// branch come from GitHub. All four rows are written in one transaction: a project
/// without an environment cannot be used, and a half-connected repository is the kind
/// of state someone has to be talked through deleting.
///
/// # Errors
///
/// Returns an error for database failures. Refusals write nothing.
pub async fn connect(
    db: &DatabaseConnection,
    github: &Github,
    workspace_id: Uuid,
    actor: Uuid,
    input: ConnectInput,
    region: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<ConnectedProject, Refused>> {
    if !github.is_configured() {
        return Ok(Err(Refused::Github(GithubProblem::NotConfigured)));
    }
    let root_directory = match clean_root(&input.root_directory) {
        Ok(root) => root,
        Err(refused) => return Ok(Err(refused)),
    };
    if let Err(refused) = may_create(db, workspace_id, actor).await? {
        return Ok(Err(refused));
    }
    if !live_installation(db, workspace_id, actor, &input.installation_id).await? {
        return Ok(Err(Refused::Github(GithubProblem::NotVisible)));
    }

    // GitHub first, outside any transaction.
    let repository = match github
        .repository(&input.installation_id, &input.repository_id)
        .await
    {
        Ok(repository) => repository,
        Err(error) => return Ok(Err(github_refusal(error))),
    };
    let branch = match input.branch.trim() {
        "" => repository.default_branch.clone(),
        chosen if chosen.len() > BRANCH_MAX => {
            return Ok(Err(field("branch", "That branch name is too long.")));
        }
        chosen => chosen.to_owned(),
    };
    let head = match github
        .head_commit(&input.installation_id, &repository.full_name, &branch)
        .await
    {
        Ok(commit) => Some(commit),
        Err(GithubError::NotFound) => {
            return Ok(Err(field(
                "branch",
                "That branch does not exist in the repository.",
            )));
        }
        // The build resolves the branch itself when it clones, so a slow GitHub here
        // should not stop the project being created.
        Err(_) => None,
    };
    let name = repository
        .full_name
        .rsplit('/')
        .next()
        .unwrap_or(&repository.full_name)
        .to_owned();

    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::ProjectCreate) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }

    let project_id = Uuid::new_v4();
    let mut project_slug = None;
    for candidate in slug::project_candidates(&name) {
        let inserted = tx
            .conn()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "INSERT INTO projects (id, workspace_id, name, slug) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (workspace_id, slug) WHERE deleted_at IS NULL DO NOTHING
                 RETURNING slug",
                [
                    project_id.into(),
                    workspace_id.into(),
                    name.clone().into(),
                    candidate.into(),
                ],
            ))
            .await?;
        if let Some(row) = inserted {
            project_slug = Some(row.try_get::<String>("", "slug")?);
            break;
        }
    }
    let Some(project_slug) = project_slug else {
        return Err(loco_rs::Error::string(
            "could not find an available project slug",
        ));
    };

    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO git_sources
                 (project_id, workspace_id, provider, installation_id, repository_id,
                  repository_full_name, default_branch)
             VALUES ($1, $2, 'github', $3, $4, $5, $6)",
            [
                project_id.into(),
                workspace_id.into(),
                input.installation_id.clone().into(),
                repository.id.clone().into(),
                repository.full_name.clone().into(),
                repository.default_branch.clone().into(),
            ],
        ))
        .await?;
    let environment_id: Uuid = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO environments
                 (project_id, workspace_id, name, kind, branch, root_directory, region)
             VALUES ($1, $2, 'production', 'production', $3, $4, $5)
             RETURNING id",
            [
                project_id.into(),
                workspace_id.into(),
                branch.clone().into(),
                root_directory.clone().into(),
                region.into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("environment insert returned no row"))?
        .try_get("", "id")?;
    let (commit, message) = head.map_or_else(
        || (String::new(), String::new()),
        |commit| (commit.sha, commit.message),
    );
    let deployment_id: Uuid = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO deployments
                 (workspace_id, environment_id, trigger, source_branch, source_commit,
                  source_message, root_directory)
             VALUES ($1, $2, 'manual', $3, $4, $5, $6)
             RETURNING id",
            [
                workspace_id.into(),
                environment_id.into(),
                branch.clone().into(),
                commit.into(),
                message.into(),
                root_directory.into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("deployment insert returned no row"))?
        .try_get("", "id")?;

    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::ProjectConnected,
            subject_type: "Project",
            subject_id: Some(project_id),
            before: None,
            after: Some(json!({ "repository": repository.full_name, "branch": branch })),
            request,
        },
    )
    .await?;
    tx.commit().await?;

    Ok(Ok(ConnectedProject {
        project_id,
        project_slug,
        environment_id,
        deployment_id,
    }))
}

async fn may_create(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<(), Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let role = role_in(&tx, workspace_id, actor).await?;
    tx.commit().await?;
    Ok(match role {
        None => Err(Refused::NotFound),
        Some(role) => rbac::require(role, Capability::ProjectCreate)
            .map_err(|forbidden| Refused::Forbidden(forbidden.0)),
    })
}

fn github_refusal(error: GithubError) -> Refused {
    Refused::Github(error.into())
}

fn field(name: &'static str, message: &str) -> Refused {
    Refused::Invalid(vec![FieldError {
        field: name,
        message: message.to_owned(),
    }])
}

/// `apps/web` from ` /apps/web/ `. A path that climbs out of the repository, or
/// that is not a plain relative path, is refused rather than repaired.
fn clean_root(input: &str) -> Result<String, Refused> {
    let trimmed = input.trim().trim_matches('/');
    let fine = trimmed.len() <= ROOT_MAX
        && !trimmed.contains('\\')
        && trimmed.split('/').all(|segment| {
            trimmed.is_empty() || !(segment.is_empty() || segment == "." || segment == "..")
        });
    if fine {
        Ok(trimmed.to_owned())
    } else {
        Err(field(
            "root_directory",
            "Use a folder inside the repository, like apps/web, or leave it empty.",
        ))
    }
}

/// A project's page: where it comes from and what its production environment is
/// doing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDetail {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub repository: Option<String>,
    pub environment_id: Uuid,
    pub branch: String,
    /// The folder it builds, relative to the repository root; empty for the root.
    pub root_directory: String,
    /// The page a release must answer before it is switched to; empty for none.
    pub release_check_path: String,
    pub region: String,
    pub status: String,
    /// `https://<hostname>`, once the controller has given the environment one.
    pub public_url: Option<String>,
    /// The version of the revision meant to be serving.
    pub active_version: Option<i32>,
    /// When the most recent deployment went live.
    pub published_at: Option<DateTimeWithTimeZone>,
}

/// One pull request's preview of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewEnvironment {
    pub pull_request: i32,
    pub branch: String,
    /// Empty until the controller has given it an address.
    pub hostname: String,
    pub status: String,
    /// The newest deployment of it: its status, commit and when it was queued.
    pub last: Option<(String, String, String, DateTimeWithTimeZone)>,
}

/// A project's open previews, newest pull request first. One exists per open pull
/// request; closing or merging it removes it.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn previews(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    project_id: Uuid,
) -> loco_rs::Result<Vec<PreviewEnvironment>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Vec::new());
    };
    if rbac::require(role, Capability::ProjectView).is_err() {
        return Ok(Vec::new());
    }
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT e.source_pull_request, e.branch, e.hostname, e.status::text AS status,
                    d.status::text AS last_status, d.source_commit, d.source_message,
                    d.queued_at
               FROM environments e
               LEFT JOIN LATERAL (
                   SELECT status, source_commit, source_message, queued_at
                     FROM deployments
                    WHERE environment_id = e.id
                    ORDER BY queued_at DESC LIMIT 1
               ) d ON true
              WHERE e.project_id = $1 AND e.kind = 'preview' AND e.deleted_at IS NULL
              ORDER BY e.source_pull_request DESC",
            [project_id.into()],
        ))
        .await?;
    tx.commit().await?;
    rows.iter()
        .map(|row| {
            let last_status: Option<String> = row.try_get("", "last_status")?;
            let last = match last_status {
                Some(status) => Some((
                    status,
                    row.try_get::<String>("", "source_commit")?,
                    row.try_get::<String>("", "source_message")?,
                    row.try_get::<DateTimeWithTimeZone>("", "queued_at")?,
                )),
                None => None,
            };
            Ok(PreviewEnvironment {
                pull_request: row.try_get("", "source_pull_request")?,
                branch: row.try_get("", "branch")?,
                hostname: row.try_get("", "hostname")?,
                status: row.try_get("", "status")?,
                last,
            })
        })
        .collect()
}

/// `https://<hostname>`, with the port sites are published on when it is not 443.
#[must_use]
pub fn public_url(hostname: &str) -> String {
    format!("https://{}", site_address(hostname))
}

/// A site's address as a person types it: the hostname, plus `:<port>` when sites are
/// published somewhere other than 443.
///
/// Production serves on 443, so this is just the hostname. A local cluster publishes
/// its ingress on 9443 (deploy/cluster/k3d.yaml), and `RYOKAI_SITES_PORT` says so;
/// without it every address in the console would lead to a refused connection.
#[must_use]
pub fn site_address(hostname: &str) -> String {
    with_port(hostname, sites_port())
}

fn sites_port() -> Option<u16> {
    std::env::var("RYOKAI_SITES_PORT")
        .ok()
        .and_then(|port| port.trim().parse().ok())
}

fn with_port(hostname: &str, port: Option<u16>) -> String {
    match port {
        Some(port) if port != 443 => format!("{hostname}:{port}"),
        _ => hostname.to_owned(),
    }
}

/// A project by slug, with its production environment.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn detail(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    slug: &str,
) -> loco_rs::Result<Result<ProjectDetail, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::ProjectView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let found = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT p.id, p.name, p.slug, g.repository_full_name, e.id AS environment_id,
                    e.branch, e.root_directory, e.release_check_path, e.region, e.status::text AS status, e.hostname,
                    r.version AS active_version,
                    (SELECT max(d.finished_at) FROM deployments d
                      WHERE d.environment_id = e.id AND d.status = 'live') AS published_at
             FROM projects p
             LEFT JOIN git_sources g ON g.project_id = p.id
             JOIN environments e ON e.project_id = p.id
                  AND e.kind = 'production' AND e.deleted_at IS NULL
             LEFT JOIN revisions r ON r.id = e.active_revision_id
             WHERE p.workspace_id = $1 AND p.slug = $2 AND p.deleted_at IS NULL",
            [workspace_id.into(), slug.into()],
        ))
        .await?;
    tx.commit().await?;
    let Some(found) = found else {
        return Ok(Err(Refused::NotFound));
    };
    let hostname: String = found.try_get("", "hostname")?;
    Ok(Ok(ProjectDetail {
        id: found.try_get("", "id")?,
        name: found.try_get("", "name")?,
        slug: found.try_get("", "slug")?,
        repository: found.try_get("", "repository_full_name")?,
        environment_id: found.try_get("", "environment_id")?,
        branch: found.try_get("", "branch")?,
        root_directory: found.try_get("", "root_directory")?,
        release_check_path: found.try_get("", "release_check_path")?,
        region: found.try_get("", "region")?,
        status: found.try_get("", "status")?,
        public_url: (!hostname.is_empty()).then(|| public_url(&hostname)),
        active_version: found.try_get("", "active_version")?,
        published_at: found.try_get("", "published_at")?,
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_address_names_the_port_only_when_it_is_not_the_default() {
        let host = "production-site-acme-1a2b3c.ryokai.test";
        assert_eq!(super::with_port(host, None), host);
        assert_eq!(super::with_port(host, Some(443)), host);
        assert_eq!(
            super::with_port(host, Some(9443)),
            "production-site-acme-1a2b3c.ryokai.test:9443"
        );
    }
}
