use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, worker_role},
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on,
        forward_only, grant_columns, grant_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_steward").await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: ["workspaces", "projects", "environments", "datastores"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![role.clone()],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("datastores")?,
                columns: [
                    "status",
                    "cluster_name",
                    "database_name",
                    "role_name",
                    "dedicated",
                    "failure_reason",
                    "available_at",
                    "updated_at",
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
                privileges: vec![
                    Privilege::Select,
                    Privilege::Insert,
                    Privilege::Update,
                    Privilege::Delete,
                ],
                tables: vec![PgIdent::new("datastore_backups")?],
                roles: vec![role.clone()],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Update],
                tables: vec![PgIdent::new("datastore_restores")?],
                roles: vec![role.clone()],
            },
        )
        .await?;
        default_table_select(manager, role.clone()).await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Role(role),
                text: "Provisions managed datastores and records their backups and restores. Holds superuser on the tenant data clusters, which is why it holds almost nothing here.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
