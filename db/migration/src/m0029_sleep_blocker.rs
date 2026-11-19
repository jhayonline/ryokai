use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, Privilege, comment_on, forward_only,
        grant_columns,
    },
};
use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};
#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(id("environments"))
                .add_column(
                    ColumnDef::new(id("sleep_blocker"))
                        .custom(id("sleep_blocker"))
                        .not_null()
                        .default("profile_disabled"),
                )
                .to_owned(),
        )
        .await?;
        comment_on(m,&CommentSpec{target:CommentTarget::Column{table:PgIdent::new("environments")?,column:PgIdent::new("sleep_blocker")?},text:"The warden's verdict on whether this environment may sleep, and why not when it may not. Written by warden, read by the dashboard; never decided here."}).await?;
        grant_columns(
            m,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("environments")?,
                columns: vec![PgIdent::new("sleep_blocker")?],
                roles: vec![PgIdent::new("ryokai_warden")?],
            },
        )
        .await
    }
    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
