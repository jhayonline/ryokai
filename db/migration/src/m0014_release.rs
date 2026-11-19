use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{
        CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on, forward_only, grant_table,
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
                    .add_column(ColumnDef::new(id("runtime_profile_id")).uuid())
                    .to_owned(),
            )
            .await?;
        let foreign_key = TableForeignKey::new()
            .name("deployments_runtime_profile_fk")
            .from_tbl(id("deployments"))
            .from_col(id("runtime_profile_id"))
            .from_col(id("workspace_id"))
            .to_tbl(id("runtime_profiles"))
            .to_col(id("id"))
            .to_col(id("workspace_id"))
            .to_owned();
        manager
            .alter_table(
                Table::alter()
                    .table(id("deployments"))
                    .add_foreign_key(&foreign_key)
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("deployments")?,
                    column: PgIdent::new("runtime_profile_id")?,
                },
                text: "The shape detection worked out. Snapshotted into the revision at release.",
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert],
                tables: vec![
                    PgIdent::new("runtime_profiles")?,
                    PgIdent::new("process_specs")?,
                ],
                roles: vec![PgIdent::new("ryokai_forge")?],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
