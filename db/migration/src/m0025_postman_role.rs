use crate::{
    identifiers::PgIdent,
    migration_support::worker_role,
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on,
        forward_only, grant_columns, grant_table,
    },
};
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_postman").await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: ["notifications", "workspaces", "members", "users"]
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
                table: PgIdent::new("notifications")?,
                columns: ["sent_at", "failed_at", "failure_reason"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![role.clone()],
            },
        )
        .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Role(role), text: "Drains the notification outbox. Reads notices across workspaces and records what happened to each; cannot write one or read anything financial." }).await
    }
    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
