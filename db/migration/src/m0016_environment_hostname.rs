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

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(id("environments"))
                    .add_column(ColumnDef::new(id("hostname")).text().not_null().default(""))
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("environments")?,
                    column: PgIdent::new("hostname")?,
                },
                text: "Derived and written by the controller, so the dashboard and the Ingress cannot disagree. Empty until first reconciled.",
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("environments")?,
                columns: vec![PgIdent::new("hostname")?],
                roles: vec![PgIdent::new("ryokai_conductor")?],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
