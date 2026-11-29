use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, Query, Table},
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

/// Stop the treasury before this runs, and start only the new version afterwards. The
/// old one settles by the wallet's cursor and leaves `settled_at` empty, so anything it
/// settles after this migration would be charged again by the new one.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(id("usage_ticks"))
                    .add_column(ColumnDef::new(id("settled_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;

        // Everything at or before a wallet's cursor is closed. Some of it may have
        // arrived late and never been charged, but nothing recorded which, and charging
        // a customer twice is worse than not charging them for it.
        manager
            .execute(
                Query::update()
                    .table(id("usage_ticks"))
                    .value(id("settled_at"), Expr::cust("now()"))
                    .and_where(Expr::cust(
                        "minute_start <= (SELECT w.usage_settled_through FROM wallets w WHERE w.workspace_id = usage_ticks.workspace_id)",
                    ))
                    .to_owned(),
            )
            .await?;

        manager
            .create_index(
                Index::create()
                    .name("usage_ticks_unsettled_idx")
                    .table(id("usage_ticks"))
                    .col(id("workspace_id"))
                    .col(id("minute_start"))
                    .and_where(Expr::col(id("settled_at")).is_null())
                    .to_owned(),
            )
            .await?;

        // This column and no other: what a minute cost stays beyond the treasury's reach.
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("usage_ticks")?,
                columns: vec![PgIdent::new("settled_at")?],
                roles: vec![PgIdent::new("ryokai_treasury")?],
            },
        )
        .await?;

        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("usage_ticks")?,
                    column: PgIdent::new("settled_at")?,
                },
                text: "When the treasury settled this tick. Null until then. Kept per tick because ticks can be written after later minutes have been settled, which a cursor over minutes would skip.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
