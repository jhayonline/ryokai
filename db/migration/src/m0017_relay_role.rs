use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, worker_role},
    postgres::{GrantSpec, Privilege, forward_only, grant_table},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_relay").await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: [
                    "deployment_log_lines",
                    "deployments",
                    "environments",
                    "revisions",
                    "replicas",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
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
