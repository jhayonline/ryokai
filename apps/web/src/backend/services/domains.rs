//! A customer's own domains, from the dashboard's side.
//!
//! This only claims, lists and lets go. Proof is the controller's: it looks for the
//! TXT record, marks the claim verified, adds the name to the environment's Ingress,
//! and records where its certificate has got to. The web tier cannot mark a claim
//! proved, and the database refuses it if it tries (m0043).

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};
use serde_json::json;

use super::{
    Refused, RequestContext,
    accounts::FieldError,
    audit::{self, AuditAction, AuditEntry},
    workspaces::role_in,
};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{
        Scope,
        scope::{self, ScopedTx},
    },
};

/// At most this many per environment.
pub const MAX_PER_ENVIRONMENT: usize = 10;

/// The label the proof lives at, in front of the claimed name. The controller looks
/// in the same place (`workers/conductor/src/hostnames.rs`).
pub const CHALLENGE_LABEL: &str = "_ryokai-challenge";

/// Public suffixes with two labels, the ones customers here actually register under.
/// A name directly under one of these is an apex, which cannot carry a CNAME.
const TWO_LABEL_SUFFIXES: [&str; 12] = [
    "com.gh", "edu.gh", "org.gh", "gov.gh", "net.gh", "co.uk", "org.uk", "com.ng", "co.za",
    "co.ke", "com.au", "co.in",
];

/// One claimed domain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Domain {
    pub id: Uuid,
    pub hostname: String,
    /// `pending`, `verified` or `failed`.
    pub verification: String,
    /// `none`, `issuing`, `issued` or `failed`.
    pub certificate: String,
    pub primary: bool,
    pub token: String,
    pub failure_reason: Option<String>,
    pub last_checked_at: Option<DateTimeWithTimeZone>,
    pub created_at: DateTimeWithTimeZone,
}

/// A domain the way a person types it, made into the hostname they mean: no scheme,
/// no path, no port, no trailing dot, lower case.
#[must_use]
pub fn normalize(input: &str) -> String {
    let mut name = input.trim().to_ascii_lowercase();
    for scheme in ["https://", "http://"] {
        if let Some(rest) = name.strip_prefix(scheme) {
            name = rest.to_owned();
        }
    }
    let name = name.split(['/', '?', '#']).next().unwrap_or_default();
    let name = name.split(':').next().unwrap_or_default();
    name.trim_end_matches('.').to_owned()
}

/// Why a hostname cannot be claimed, or `None`.
#[must_use]
pub fn complaint_about(hostname: &str) -> Option<&'static str> {
    let label_ok = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    let labels: Vec<&str> = hostname.split('.').collect();
    if hostname.len() > 253 || labels.len() < 2 || !labels.iter().all(|label| label_ok(label)) {
        return Some("Enter a domain such as shop.example.com, without https:// or a path.");
    }
    let platform = ["ryokai.app", "ryokai.localhost", "ryokai.test", "localhost"];
    if platform
        .iter()
        .any(|base| hostname == *base || hostname.ends_with(&format!(".{base}")))
    {
        return Some("That is one of Ryokai's own addresses. Add a domain you own.");
    }
    None
}

/// Whether the name is the registered domain itself rather than a name under it. An
/// apex cannot have a CNAME record, so it is pointed here differently.
#[must_use]
pub fn is_apex(hostname: &str) -> bool {
    let labels = hostname.split('.').count();
    let two_label_suffix = TWO_LABEL_SUFFIXES
        .iter()
        .any(|suffix| hostname.ends_with(&format!(".{suffix}")));
    labels == if two_label_suffix { 3 } else { 2 }
}

/// A fresh proof token. Never rotated once given, so a slow registrar cannot leave a
/// customer holding a record for a token that has since changed.
fn token() -> String {
    format!("ryokai-verify-{}", Uuid::new_v4().simple())
}

fn invalid(field: &'static str, message: &str) -> Refused {
    Refused::Invalid(vec![FieldError {
        field,
        message: message.to_owned(),
    }])
}

async fn allowed(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    capability: Capability,
) -> loco_rs::Result<Result<ScopedTx, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, capability) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    Ok(Ok(tx))
}

async fn environment_exists(
    tx: &ScopedTx,
    workspace_id: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<bool> {
    Ok(tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id FROM environments
              WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL FOR UPDATE",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?
        .is_some())
}

async fn rows(tx: &ScopedTx, environment_id: Uuid) -> loco_rs::Result<Vec<Domain>> {
    let found = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id, hostname, verification::text AS verification,
                    certificate::text AS certificate, \"primary\", verification_token,
                    failure_reason, last_checked_at, created_at
               FROM hostnames
              WHERE environment_id = $1 AND deleted_at IS NULL
              ORDER BY \"primary\" DESC, created_at",
            [environment_id.into()],
        ))
        .await?;
    found
        .iter()
        .map(|row| {
            Ok(Domain {
                id: row.try_get("", "id")?,
                hostname: row.try_get("", "hostname")?,
                verification: row.try_get("", "verification")?,
                certificate: row.try_get("", "certificate")?,
                primary: row.try_get("", "primary")?,
                token: row.try_get("", "verification_token")?,
                failure_reason: row.try_get("", "failure_reason")?,
                last_checked_at: row.try_get("", "last_checked_at")?,
                created_at: row.try_get("", "created_at")?,
            })
        })
        .collect()
}

/// An environment's domains, the primary first.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<Vec<Domain>, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentView).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let found = rows(&tx, environment_id).await?;
    tx.commit().await?;
    Ok(Ok(found))
}

/// Every domain in the workspace, with its project, newest first.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list_workspace(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Vec<(String, String, Domain)>, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentView).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let found = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT h.id, h.hostname, h.verification::text AS verification,
                    h.certificate::text AS certificate, h.\"primary\", h.verification_token,
                    h.failure_reason, h.last_checked_at, h.created_at,
                    p.slug AS project_slug, p.name AS project_name
               FROM hostnames h
               JOIN environments e ON e.id = h.environment_id AND e.deleted_at IS NULL
               JOIN projects p ON p.id = e.project_id AND p.deleted_at IS NULL
              WHERE h.workspace_id = $1 AND h.deleted_at IS NULL
              ORDER BY h.created_at DESC",
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    found
        .iter()
        .map(|row| {
            Ok((
                row.try_get("", "project_slug")?,
                row.try_get("", "project_name")?,
                Domain {
                    id: row.try_get("", "id")?,
                    hostname: row.try_get("", "hostname")?,
                    verification: row.try_get("", "verification")?,
                    certificate: row.try_get("", "certificate")?,
                    primary: row.try_get("", "primary")?,
                    token: row.try_get("", "verification_token")?,
                    failure_reason: row.try_get("", "failure_reason")?,
                    last_checked_at: row.try_get("", "last_checked_at")?,
                    created_at: row.try_get("", "created_at")?,
                },
            ))
        })
        .collect::<loco_rs::Result<Vec<_>>>()
        .map(Ok)
}

/// Claims a domain for an environment. It is served once the TXT record is found.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn add(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    input: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<String, Refused>> {
    let hostname = normalize(input);
    if let Some(complaint) = complaint_about(&hostname) {
        return Ok(Err(invalid("hostname", complaint)));
    }
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentCreate).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id).await? {
        return Ok(Err(Refused::NotFound));
    }
    let existing = rows(&tx, environment_id).await?;
    if existing.iter().any(|domain| domain.hostname == hostname) {
        return Ok(Err(invalid(
            "hostname",
            "This project already has that domain.",
        )));
    }
    if existing.len() >= MAX_PER_ENVIRONMENT {
        return Ok(Err(invalid(
            "hostname",
            "A project can have at most ten domains.",
        )));
    }
    // Claims are unique across every workspace, and another workspace's rows are
    // invisible here, so the unique index is what answers "taken".
    let inserted = tx
        .conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO hostnames (workspace_id, environment_id, hostname, verification_token)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT DO NOTHING",
            [
                workspace_id.into(),
                environment_id.into(),
                hostname.clone().into(),
                token().into(),
            ],
        ))
        .await?;
    if inserted.rows_affected() == 0 {
        return Ok(Err(invalid(
            "hostname",
            "Another Ryokai project has already claimed that domain. If it is yours, remove it there first.",
        )));
    }
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DomainAdded,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            before: None,
            after: Some(json!({ "hostname": hostname })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(hostname))
}

/// Stops serving a domain. Its certificate goes with it on the next reconcile.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn remove(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    domain_id: Uuid,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<String, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentCreate).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id).await? {
        return Ok(Err(Refused::NotFound));
    }
    let existing = rows(&tx, environment_id).await?;
    let Some(domain) = existing.into_iter().find(|domain| domain.id == domain_id) else {
        return Ok(Err(Refused::NotFound));
    };
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE hostnames SET deleted_at = now(), \"primary\" = false, updated_at = now()
              WHERE id = $1",
            [domain_id.into()],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DomainRemoved,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            before: Some(json!({ "hostname": domain.hostname })),
            after: None,
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(domain.hostname))
}

/// Makes a verified domain the one every other name redirects to.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn make_primary(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    domain_id: Uuid,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<String, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentCreate).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id).await? {
        return Ok(Err(Refused::NotFound));
    }
    let existing = rows(&tx, environment_id).await?;
    let Some(domain) = existing.iter().find(|domain| domain.id == domain_id) else {
        return Ok(Err(Refused::NotFound));
    };
    if domain.verification != "verified" {
        return Ok(Err(invalid(
            "hostname",
            "Only a verified domain can be the primary one.",
        )));
    }
    let previous = existing
        .iter()
        .find(|domain| domain.primary)
        .map(|domain| domain.hostname.clone());
    // Cleared first: at most one primary per environment is a unique index.
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE hostnames SET \"primary\" = false, updated_at = now()
              WHERE environment_id = $1 AND \"primary\" AND deleted_at IS NULL",
            [environment_id.into()],
        ))
        .await?;
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE hostnames SET \"primary\" = true, updated_at = now() WHERE id = $1",
            [domain_id.into()],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DomainMadePrimary,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            before: Some(json!({ "primary": previous })),
            after: Some(json!({ "primary": domain.hostname })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(domain.hostname.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_address_becomes_the_hostname_meant() {
        assert_eq!(
            normalize("  https://Shop.Example.com/pricing?x=1 "),
            "shop.example.com"
        );
        assert_eq!(normalize("example.com."), "example.com");
        assert_eq!(
            normalize("http://www.example.com.gh:8080"),
            "www.example.com.gh"
        );
    }

    #[test]
    fn only_real_domains_someone_could_own_are_accepted() {
        for good in [
            "example.com",
            "shop.example.com",
            "my-shop.com.gh",
            "a1.b2.io",
        ] {
            assert_eq!(complaint_about(good), None, "{good}");
        }
        for bad in [
            "",
            "localhost",
            "example",
            "-bad.com",
            "bad-.com",
            "under_score.com",
            "site.ryokai.app",
            "x.ryokai.localhost",
        ] {
            assert!(complaint_about(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn apexes_include_ghanaian_second_level_domains() {
        assert!(is_apex("example.com"));
        assert!(is_apex("example.com.gh"));
        assert!(!is_apex("www.example.com"));
        assert!(!is_apex("shop.example.com.gh"));
    }
}
