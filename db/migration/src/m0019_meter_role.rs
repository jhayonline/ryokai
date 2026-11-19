use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, worker_role},
    postgres::{
        CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on, forward_only, grant_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_meter").await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: [
                    "workspaces",
                    "projects",
                    "environments",
                    "revisions",
                    "runtime_profiles",
                    "process_specs",
                    "replicas",
                    "deployments",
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
                privileges: vec![Privilege::Select, Privilege::Insert],
                tables: vec![PgIdent::new("usage_ticks")?],
                roles: vec![role.clone()],
            },
        )
        .await?;
        default_table_select(manager, role.clone()).await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Role(role),
                text: "Accrues usage ticks. SELECT on lifetimes, INSERT on usage_ticks, and nothing else. No UPDATE or DELETE on usage_ticks at all.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
