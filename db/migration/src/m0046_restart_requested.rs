use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{CommentSpec, CommentTarget, comment_on, forward_only},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(id("environments"))
                    .add_column(
                        ColumnDef::new(id("restart_requested_at")).timestamp_with_time_zone(),
                    )
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("environments")?,
                    column: PgIdent::new("restart_requested_at")?,
                },
                text: "When a customer last retried a rollback that had not started. The controller puts it on the pods, so a retry replaces them although the revision is unchanged. Never cleared: clearing it would restart them again.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
