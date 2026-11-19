use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, worker_role},
    postgres::{GrantSpec, Privilege, forward_only, grant_table},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

async fn grant(
    manager: &SchemaManager<'_>,
    role: &PgIdent,
    privileges: Vec<Privilege>,
    tables: &'static [&'static str],
) -> Result<(), DbErr> {
    grant_table(
        manager,
        &GrantSpec {
            privileges,
            tables: tables
                .iter()
                .copied()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
            roles: vec![role.clone()],
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_forge").await?;
        grant(
            manager,
            &role,
            vec![Privilege::Select],
            &[
                "workspaces",
                "projects",
                "environments",
                "git_sources",
                "github_installations",
                "runtime_profiles",
                "process_specs",
            ],
        )
        .await?;
        grant(
            manager,
            &role,
            vec![Privilege::Select, Privilege::Update],
            &["deployments"],
        )
        .await?;
        grant(
            manager,
            &role,
            vec![Privilege::Select, Privilege::Insert],
            &["artifacts", "deployment_log_lines", "audit_log_entries"],
        )
        .await?;
        default_table_select(manager, role).await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
