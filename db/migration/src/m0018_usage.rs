use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, IndexOrder, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::{create_enum, id, tenant_policy, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_enum(
            manager,
            "billable_resource",
            &[
                "process_compute",
                "persistent_volume",
                "managed_database",
                "egress_bandwidth",
                "build_minutes",
                "reserved_capacity",
            ],
        )
        .await?;
        create_enum(
            manager,
            "usage_subject",
            &[
                "replica",
                "deployment",
                "volume",
                "datastore",
                "environment",
            ],
        )
        .await?;
        manager
            .create_table(
                Table::create()
                    .table(id("usage_ticks"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("subject_kind"))
                            .custom(id("usage_subject"))
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("subject_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid())
                    .col(
                        ColumnDef::new(id("resource"))
                            .custom(id("billable_resource"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("minute_start"))
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("quantity")).big_integer().not_null())
                    .col(ColumnDef::new(id("unit")).text().not_null())
                    .col(
                        ColumnDef::new(id("rate_micropesewas"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("amount_micropesewas"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("shape")).text())
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("usage_ticks_workspace_id_fkey")
                            .from(id("usage_ticks"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("usage_ticks_environment_fk")
                            .from(id("usage_ticks"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .index(
                        Index::create()
                            .name("usage_ticks_subject_minute_key")
                            .col(id("subject_id"))
                            .col(id("resource"))
                            .col(id("minute_start"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "usage_ticks_minute_truncated",
                "minute_start = date_trunc('minute', minute_start)",
            ),
            ("usage_ticks_quantity_positive", "quantity > 0"),
            ("usage_ticks_rate_non_negative", "rate_micropesewas >= 0"),
            (
                "usage_ticks_amount_matches",
                "amount_micropesewas = quantity * rate_micropesewas",
            ),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("usage_ticks")?,
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("usage_ticks")?),
                text: "One minute of one billable resource, append-only. Unique on (subject_id, resource, minute_start) so a restarted meter cannot double-bill. Amounts are micropesewas: a nano process minute costs 0.069 pesewas, which integer pesewas cannot represent.",
            },
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("usage_ticks_workspace_minute_idx")
                    .table(id("usage_ticks"))
                    .col(id("workspace_id"))
                    .col((id("minute_start"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("usage_ticks_environment_minute_idx")
                    .table(id("usage_ticks"))
                    .col(id("environment_id"))
                    .col((id("minute_start"), IndexOrder::Desc))
                    .and_where(Expr::col(id("environment_id")).is_not_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("usage_ticks_resource_minute_idx")
                    .table(id("usage_ticks"))
                    .col(id("resource"))
                    .col((id("minute_start"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        tenant_policy(manager, "usage_ticks", "usage_ticks_in_scope").await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert, Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("usage_ticks")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
