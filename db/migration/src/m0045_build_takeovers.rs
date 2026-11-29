use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, add_check_constraint, comment_on,
        forward_only,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(id("deployments"))
                    .add_column(
                        ColumnDef::new(id("takeovers"))
                            .integer()
                            .not_null()
                            .default(0),
                    )
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("deployments")?,
                name: PgIdent::new("deployments_takeovers_not_negative")?,
                expression: "takeovers >= 0",
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("deployments")?,
                    column: PgIdent::new("takeovers")?,
                },
                text: "How many times a builder has picked this up after another stopped partway. Limited, so a build that stops every builder that touches it cannot hold up the queue for good.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
