use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{CommentSpec, CommentTarget, comment_on, forward_only},
};
use sea_orm_migration::{prelude::*, sea_orm::sea_query::extension::postgres::Type};

#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_type(
                Type::alter()
                    .name(id("payment_channel"))
                    .add_value("bank_transfer")
                    .to_owned(),
            )
            .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Type(PgIdent::new("payment_channel")?), text: "Every way money can arrive. Which of these a deployment offers is decided by the payment provider at runtime, not here." }).await
    }
    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
