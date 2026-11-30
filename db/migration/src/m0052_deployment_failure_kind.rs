use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::{create_enum, id},
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, Privilege,
        add_check_constraint, comment_on, forward_only, grant_columns,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

/// What a deployment failed at, recorded as it fails. Worked out from its times, it was
/// often wrong, and what to do next depends on it.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_enum(
            manager,
            "deployment_failure_kind",
            &[
                "detecting",
                "building",
                "publishing",
                "copying",
                "copy_refused",
                "checking",
                "previous",
                "starting",
                "suspended",
                "superseded",
            ],
        )
        .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(id("deployments"))
                    .add_column(
                        ColumnDef::new(id("failure_kind")).custom(id("deployment_failure_kind")),
                    )
                    .add_column(
                        ColumnDef::new(id("automatic"))
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(id("release_check_data"))
                    .add_column(
                        ColumnDef::new(id("refused"))
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("deployments")?,
                name: PgIdent::new("deployments_kind_is_of_a_failure")?,
                expression: "failure_kind IS NULL OR status = 'failed'",
            },
        )
        .await?;

        for (privilege, table, column, role) in [
            (
                Privilege::Update,
                "deployments",
                "failure_kind",
                "ryokai_releaser",
            ),
            (
                Privilege::Insert,
                "deployments",
                "automatic",
                "ryokai_releaser",
            ),
            (
                Privilege::Update,
                "release_check_data",
                "refused",
                "ryokai_steward",
            ),
        ] {
            grant_columns(
                manager,
                &ColumnGrantSpec {
                    privilege,
                    table: PgIdent::new(table)?,
                    columns: vec![PgIdent::new(column)?],
                    roles: vec![PgIdent::new(role)?],
                },
            )
            .await?;
        }

        for (table, column, text) in [
            (
                "deployments",
                "failure_kind",
                "What it failed at. Null for one that has not failed, or that failed before this was recorded.",
            ),
            (
                "deployments",
                "automatic",
                "Started by the release step itself, to run earlier code with newer variables. It going live does not mean that a release that failed has been fixed.",
            ),
            (
                "release_check_data",
                "refused",
                "With failure_reason: the data can never be copied as it is, so trying again cannot help.",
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
