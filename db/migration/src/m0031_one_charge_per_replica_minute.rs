use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{CommentSpec, CommentTarget, comment_on, forward_only},
};
use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index},
};
#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_index(
            Index::create()
                .name("usage_ticks_one_charge_per_replica_minute")
                .table(id("usage_ticks"))
                .col(id("subject_id"))
                .col(id("minute_start"))
                .unique()
                .and_where(Expr::col(id("subject_kind")).eq("replica"))
                .to_owned(),
        )
        .await?;
        comment_on(m,&CommentSpec{target:CommentTarget::Index(PgIdent::new("usage_ticks_one_charge_per_replica_minute")?),text:"A minute of one replica is charged once, under whichever resource claimed it first. Without this, buying reserved capacity rebills every minute the meter re-scans."}).await
    }
    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
