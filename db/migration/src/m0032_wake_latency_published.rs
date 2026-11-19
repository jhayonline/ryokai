use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_table,
    },
};
use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{Expr, Table},
};
#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.create_table(
            Table::create()
                .table(id("wake_latency_stats"))
                .col(
                    ColumnDef::new(id("framework"))
                        .text()
                        .not_null()
                        .primary_key(),
                )
                .col(ColumnDef::new(id("measured")).integer().not_null())
                .col(ColumnDef::new(id("p50_ms")).integer().not_null())
                .col(ColumnDef::new(id("p95_ms")).integer().not_null())
                .col(
                    ColumnDef::new(id("window_start"))
                        .timestamp_with_time_zone()
                        .not_null(),
                )
                .col(
                    ColumnDef::new(id("window_end"))
                        .timestamp_with_time_zone()
                        .not_null(),
                )
                .col(
                    ColumnDef::new(id("computed_at"))
                        .timestamp_with_time_zone()
                        .not_null()
                        .default(Expr::cust("now()")),
                )
                .to_owned(),
        )
        .await?;
        for (n, e) in [
            ("wake_latency_stats_measured_positive", "measured > 0"),
            ("wake_latency_stats_percentiles_ordered", "p95_ms >= p50_ms"),
            (
                "wake_latency_stats_window_ordered",
                "window_end > window_start",
            ),
        ] {
            add_check_constraint(
                m,
                &CheckConstraintSpec {
                    table: PgIdent::new("wake_latency_stats")?,
                    name: PgIdent::new(n)?,
                    expression: e,
                },
            )
            .await?;
        }
        comment_on(m,&CommentSpec{target:CommentTarget::Table(PgIdent::new("wake_latency_stats")?),text:"Published per-framework cold-start figures, aggregated across every workspace by warden. No tenant data: a framework, a sample count, two percentiles and the window they cover."}).await?;
        comment_on(m,&CommentSpec{target:CommentTarget::Column{table:PgIdent::new("wake_latency_stats")?,column:PgIdent::new("measured")?},text:"How many measured wakes the percentiles come from. Shown wherever they are, because a p95 over six wakes is not a statistic."}).await?;
        grant_table(
            m,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: vec![PgIdent::new("wake_latency_stats")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        grant_table(
            m,
            &GrantSpec {
                privileges: vec![
                    Privilege::Select,
                    Privilege::Insert,
                    Privilege::Update,
                    Privilege::Delete,
                ],
                tables: vec![PgIdent::new("wake_latency_stats")?],
                roles: vec![PgIdent::new("ryokai_warden")?],
            },
        )
        .await
    }
    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
