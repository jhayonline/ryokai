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
                    .add_column(ColumnDef::new(id("build_started_at")).timestamp_with_time_zone())
                    .add_column(ColumnDef::new(id("build_finished_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;
        for (column, text) in [
            (
                "build_started_at",
                "When the build Job was created. Distinct from started_at, which is when the deployment was claimed.",
            ),
            (
                "build_finished_at",
                "When the build Job stopped, successfully or not. Build minutes are metered on [build_started_at, build_finished_at] so a customer is not charged for the release step waiting on a readiness probe.",
            ),
        ] {
            comment_on(
                manager,
                &CommentSpec {
                    target: CommentTarget::Column {
                        table: PgIdent::new("deployments")?,
                        column: PgIdent::new(column)?,
                    },
                    text,
                },
            )
            .await?;
        }
        for (name, expression) in [
            (
                "deployments_build_window_ordered",
                "build_finished_at IS NULL OR build_started_at IS NOT NULL",
            ),
            (
                "deployments_build_window_forward",
                "build_finished_at IS NULL OR build_started_at IS NULL OR build_finished_at >= build_started_at",
            ),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("deployments")?,
                    name: PgIdent::new(name)?,
                    expression,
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
