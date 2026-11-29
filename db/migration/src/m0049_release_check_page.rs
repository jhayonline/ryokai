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
        for (table, constraint, text) in [
            (
                "environments",
                "environments_release_check_path",
                "The page the next release must answer successfully before the environment is switched to it, which the customer's code uses to test its own database and services. Empty to check only that it starts.",
            ),
            (
                "revisions",
                "revisions_release_check_path",
                "The environment's release_check_path when this was released. A rollback is checked with its own, because older code may not have a newer page.",
            ),
        ] {
            manager
                .alter_table(
                    Table::alter()
                        .table(id(table))
                        .add_column(
                            ColumnDef::new(id("release_check_path"))
                                .text()
                                .not_null()
                                .default(""),
                        )
                        .to_owned(),
                )
                .await?;
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new(table)?,
                    name: PgIdent::new(constraint)?,
                    // Visible ASCII only: it goes into a request as it is.
                    expression: "release_check_path = '' OR (release_check_path ~ '^/[!-~]*$' AND length(release_check_path) <= 255)",
                },
            )
            .await?;
            comment_on(
                manager,
                &CommentSpec {
                    target: CommentTarget::Column {
                        table: PgIdent::new(table)?,
                        column: PgIdent::new("release_check_path")?,
                    },
                    text,
                },
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
