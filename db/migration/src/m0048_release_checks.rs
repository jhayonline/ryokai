use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{Expr, Query, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, Privilege, comment_on, forward_only,
        grant_columns,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

/// A release is checked, in a copy that gets no traffic, before the environment is
/// switched to it.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(id("deployments"))
                    .add_column(ColumnDef::new(id("switched_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;
        // Until now, a deployment's environment was switched to its revision as soon as
        // it had one. When is the time the release step already counted from.
        manager
            .execute(
                Query::update()
                    .table(id("deployments"))
                    .value(
                        id("switched_at"),
                        Expr::cust(
                            "(SELECT greatest(r.created_at, deployments.started_at) FROM revisions r WHERE r.id = deployments.revision_id)",
                        ),
                    )
                    .and_where(Expr::col(id("revision_id")).is_not_null())
                    .to_owned(),
            )
            .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(id("environments"))
                    .add_column(ColumnDef::new(id("checking_deployment_id")).uuid())
                    .add_foreign_key(
                        TableForeignKey::new()
                            .name("environments_checking_deployment_fk")
                            .from_tbl(id("environments"))
                            .from_col(id("checking_deployment_id"))
                            .from_col(id("workspace_id"))
                            .to_tbl(id("deployments"))
                            .to_col(id("id"))
                            .to_col(id("workspace_id")),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(id("replicas"))
                    .add_column(ColumnDef::new(id("checking_deployment_id")).uuid())
                    .to_owned(),
            )
            .await?;

        for (table, column) in [
            ("environments", "checking_deployment_id"),
            ("deployments", "switched_at"),
        ] {
            grant_columns(
                manager,
                &ColumnGrantSpec {
                    privilege: Privilege::Update,
                    table: PgIdent::new(table)?,
                    columns: vec![PgIdent::new(column)?],
                    roles: vec![PgIdent::new("ryokai_releaser")?],
                },
            )
            .await?;
        }

        for (table, column, text) in [
            (
                "environments",
                "checking_deployment_id",
                "The deployment whose revision is being started in a copy that gets no traffic. The environment is switched to it only if it works; until then active_revision_id is untouched.",
            ),
            (
                "deployments",
                "switched_at",
                "When the environment was switched to this deployment's revision. Null while it is being checked, and for good if it did not pass.",
            ),
            (
                "replicas",
                "checking_deployment_id",
                "Set on a copy started to check a deployment, and names it. It gets no traffic, so it is never what is serving. It is metered like any other.",
            ),
        ] {
            comment_on(
                manager,
                &CommentSpec {
                    target: CommentTarget::Column {
                        table: PgIdent::new(table)?,
                        column: PgIdent::new(column)?,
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
