use crate::{
    identifiers::PgIdent,
    migration_support::{create_enum, id, tenant_policy, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_columns, revoke_table,
    },
};
use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, IndexOrder, Table},
};

#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_enum(
            manager,
            "wake_trigger",
            &["request", "deploy", "manual", "resumed"],
        )
        .await?;
        create_enum(
            manager,
            "sleep_blocker",
            &[
                "eligible",
                "not_web",
                "replica_floor",
                "always_warm",
                "profile_disabled",
            ],
        )
        .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(id("replicas"))
                    .add_column(ColumnDef::new(id("ready_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;
        comment_on(manager,&CommentSpec{target:CommentTarget::Column{table:PgIdent::new("replicas")?,column:PgIdent::new("ready_at")?},text:"First time this pod passed readiness. Written once; a later restart does not move it."}).await?;
        manager
            .create_table(
                Table::create()
                    .table(id("sleep_windows"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("slept_at"))
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("woke_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("wake_trigger")).custom(id("wake_trigger")))
                    .col(ColumnDef::new(id("wake_latency_ms")).integer())
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("sleep_windows_workspace_id_fkey")
                            .from(id("sleep_windows"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("sleep_windows_environment_fk")
                            .from(id("sleep_windows"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        for (n, e) in [
            (
                "sleep_windows_wake_is_complete",
                "(woke_at IS NULL) = (wake_trigger IS NULL)",
            ),
            (
                "sleep_windows_wake_follows_sleep",
                "woke_at IS NULL OR woke_at >= slept_at",
            ),
            (
                "sleep_windows_latency_needs_a_wake",
                "wake_latency_ms IS NULL OR woke_at IS NOT NULL",
            ),
            (
                "sleep_windows_latency_not_negative",
                "wake_latency_ms IS NULL OR wake_latency_ms >= 0",
            ),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("sleep_windows")?,
                    name: PgIdent::new(n)?,
                    expression: e,
                },
            )
            .await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("sleep_windows_one_open_per_environment")
                    .table(id("sleep_windows"))
                    .col(id("environment_id"))
                    .unique()
                    .and_where(Expr::col(id("woke_at")).is_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("sleep_windows_environment_idx")
                    .table(id("sleep_windows"))
                    .col(id("environment_id"))
                    .col((id("slept_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("sleep_windows_measured_idx")
                    .table(id("sleep_windows"))
                    .col((id("woke_at"), IndexOrder::Desc))
                    .and_where(Expr::col(id("wake_latency_ms")).is_not_null())
                    .to_owned(),
            )
            .await?;
        tenant_policy(manager, "sleep_windows", "sleep_windows_in_scope").await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert, Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("sleep_windows")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("replicas")?,
                columns: vec![PgIdent::new("ready_at")?],
                roles: vec![PgIdent::new("ryokai_conductor")?],
            },
        )
        .await?;
        comment_on(manager,&CommentSpec{target:CommentTarget::Table(PgIdent::new("sleep_windows")?),text:"Every sleep and its wake, with measured latency. Written by warden, read by the dashboard and by whatever publishes the cold-start numbers."}).await
    }
    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
