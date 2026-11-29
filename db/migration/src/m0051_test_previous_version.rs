use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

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

/// Once a release has passed its check, what is live is tried on the data it changed,
/// because a rollback brings back code and not data.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(id("deployments"))
                    .add_column(ColumnDef::new(id("previous_revision_id")).uuid())
                    .add_column(ColumnDef::new(id("previous_tested_at")).timestamp_with_time_zone())
                    .add_column(
                        ColumnDef::new(id("breaks_previous"))
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .add_column(ColumnDef::new(id("released_anyway_by_user_id")).uuid())
                    .to_owned(),
            )
            .await?;

        for (privilege, table, columns) in [
            (
                Privilege::Update,
                "deployments",
                &[
                    "previous_revision_id",
                    "previous_tested_at",
                    "breaks_previous",
                ][..],
            ),
            // Only whether there are any. Not the values.
            (
                Privilege::Select,
                "release_check_variables",
                &["environment_id"][..],
            ),
        ] {
            grant_columns(
                manager,
                &ColumnGrantSpec {
                    privilege,
                    table: PgIdent::new(table)?,
                    columns: columns
                        .iter()
                        .copied()
                        .map(PgIdent::new)
                        .collect::<Result<_, _>>()?,
                    roles: vec![PgIdent::new("ryokai_releaser")?],
                },
            )
            .await?;
        }

        for (column, text) in [
            (
                "previous_revision_id",
                "The revision that was live when this passed its check, and is tried on the data this changed. Null if that was not needed.",
            ),
            (
                "previous_tested_at",
                "When trying previous_revision_id began. Its time is counted from here.",
            ),
            (
                "breaks_previous",
                "Failed because previous_revision_id did not work on the data this changed, so a rollback might not either. It may be released anyway.",
            ),
            (
                "released_anyway_by_user_id",
                "Who chose to release this although it had broken the previous revision. That is then not tried.",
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
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
