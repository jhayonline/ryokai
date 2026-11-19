use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, worker_role},
    postgres::{ColumnGrantSpec, GrantSpec, Privilege, forward_only, grant_columns, grant_table},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_conductor").await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: [
                    "workspaces",
                    "projects",
                    "environments",
                    "revisions",
                    "artifacts",
                    "runtime_profiles",
                    "process_specs",
                    "secret_bundles",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
                roles: vec![role.clone()],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Insert, Privilege::Update],
                tables: vec![PgIdent::new("replicas")?],
                roles: vec![role.clone()],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("environments")?,
                columns: ["status", "updated_at"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![role.clone()],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Insert],
                tables: vec![PgIdent::new("audit_log_entries")?],
                roles: vec![role.clone()],
            },
        )
        .await?;
        default_table_select(manager, role).await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
