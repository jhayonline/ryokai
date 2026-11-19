use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, IndexOrder, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::{
        create_enum, id, tenant_policy, timestamp, update_trigger, uuid_primary_key,
    },
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_columns, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

async fn check(
    manager: &SchemaManager<'_>,
    table: &'static str,
    name: &'static str,
    expression: &'static str,
) -> Result<(), DbErr> {
    add_check_constraint(
        manager,
        &CheckConstraintSpec {
            table: PgIdent::new(table)?,
            name: PgIdent::new(name)?,
            expression,
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_enum(
            manager,
            "ledger_kind",
            &["topup", "usage_debit", "adjustment", "refund", "reversal"],
        )
        .await?;
        create_enum(
            manager,
            "topup_status",
            &["pending", "succeeded", "failed", "abandoned"],
        )
        .await?;
        create_enum(
            manager,
            "payment_channel",
            &["mtn_momo", "telecel_cash", "at_money", "card"],
        )
        .await?;
        create_enum(manager, "budget_action", &["notify", "notify_and_stop"]).await?;
        manager
            .alter_table(
                Table::alter()
                    .table(id("wallets"))
                    .add_column(
                        ColumnDef::new(id("unsettled_micropesewas"))
                            .big_integer()
                            .not_null()
                            .default(0),
                    )
                    .add_column(
                        ColumnDef::new(id("usage_settled_through")).timestamp_with_time_zone(),
                    )
                    .add_column(
                        ColumnDef::new(id("low_balance_notified_at")).timestamp_with_time_zone(),
                    )
                    .add_column(ColumnDef::new(id("suspended_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "wallets",
            "wallets_unsettled_micropesewas_check",
            "unsettled_micropesewas >= 0",
        )
        .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Column { table: PgIdent::new("wallets")?, column: PgIdent::new("unsettled_micropesewas")? }, text: "Sub-pesewa usage carried between settlements. The live figure a customer sees is balance minus this." }).await?;

        manager
            .create_table(
                Table::create()
                    .table(id("top_ups"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("wallet_id")).uuid().not_null())
                    .col(ColumnDef::new(id("provider")).text().not_null())
                    .col(ColumnDef::new(id("provider_reference")).text().not_null())
                    .col(
                        ColumnDef::new(id("channel"))
                            .custom(id("payment_channel"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("status"))
                            .custom(id("topup_status"))
                            .not_null()
                            .default("pending"),
                    )
                    .col(
                        ColumnDef::new(id("amount_pesewas"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("fee_pesewas"))
                            .big_integer()
                            .not_null()
                            .default(0),
                    )
                    .col(ColumnDef::new(id("account_hint")).text())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(ColumnDef::new(id("initiated_by_user_id")).uuid())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .col(ColumnDef::new(id("settled_at")).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("top_ups_workspace_id_fkey")
                            .from(id("top_ups"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("top_ups_wallet_id_fkey")
                            .from(id("top_ups"), id("wallet_id"))
                            .to(id("wallets"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("top_ups_initiated_by_user_id_fkey")
                            .from(id("top_ups"), id("initiated_by_user_id"))
                            .to(id("users"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .index(
                        Index::create()
                            .name("top_ups_provider_reference_key")
                            .col(id("provider"))
                            .col(id("provider_reference"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            ("top_ups_amount_pesewas_check", "amount_pesewas > 0"),
            ("top_ups_fee_pesewas_check", "fee_pesewas >= 0"),
            (
                "top_ups_settled_has_a_time",
                "(status = 'succeeded') = (settled_at IS NOT NULL)",
            ),
            (
                "top_ups_failure_has_a_reason",
                "status <> 'failed' OR failure_reason IS NOT NULL",
            ),
            (
                "top_ups_account_hint_is_a_hint",
                "account_hint IS NULL OR length(account_hint) <= 8",
            ),
        ] {
            check(manager, "top_ups", name, expression).await?;
        }
        update_trigger(manager, "top_ups", "top_ups_set_updated_at").await?;
        manager
            .create_index(
                Index::create()
                    .name("top_ups_workspace_idx")
                    .table(id("top_ups"))
                    .col(id("workspace_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("top_ups_pending_idx")
                    .table(id("top_ups"))
                    .col(id("created_at"))
                    .and_where(Expr::col(id("status")).eq("pending"))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("ledger_entries"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("wallet_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("kind"))
                            .custom(id("ledger_kind"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("amount_pesewas"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("balance_after_pesewas"))
                            .big_integer()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("top_up_id")).uuid())
                    .col(ColumnDef::new(id("period_start")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("period_end")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("reverses_entry_id")).uuid())
                    .col(ColumnDef::new(id("actor_user_id")).uuid())
                    .col(ColumnDef::new(id("reason")).text())
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("ledger_entries_workspace_id_fkey")
                            .from(id("ledger_entries"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("ledger_entries_wallet_id_fkey")
                            .from(id("ledger_entries"), id("wallet_id"))
                            .to(id("wallets"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("ledger_entries_top_up_id_fkey")
                            .from(id("ledger_entries"), id("top_up_id"))
                            .to(id("top_ups"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("ledger_entries_reverses_entry_id_fkey")
                            .from(id("ledger_entries"), id("reverses_entry_id"))
                            .to(id("ledger_entries"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("ledger_entries_actor_user_id_fkey")
                            .from(id("ledger_entries"), id("actor_user_id"))
                            .to(id("users"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "ledger_entries_sign_matches_kind",
                "CASE kind WHEN 'topup' THEN amount_pesewas > 0 WHEN 'usage_debit' THEN amount_pesewas < 0 WHEN 'refund' THEN amount_pesewas < 0 ELSE true END",
            ),
            (
                "ledger_entries_usage_has_a_window",
                "(kind = 'usage_debit') = (period_start IS NOT NULL AND period_end IS NOT NULL)",
            ),
            (
                "ledger_entries_window_ordered",
                "period_end IS NULL OR period_end >= period_start",
            ),
            (
                "ledger_entries_adjustment_has_a_reason",
                "kind <> 'adjustment' OR reason IS NOT NULL",
            ),
            (
                "ledger_entries_reversal_names_an_entry",
                "kind <> 'reversal' OR reverses_entry_id IS NOT NULL",
            ),
        ] {
            check(manager, "ledger_entries", name, expression).await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("ledger_entries_usage_window_key")
                    .table(id("ledger_entries"))
                    .col(id("wallet_id"))
                    .col(id("period_start"))
                    .col(id("period_end"))
                    .unique()
                    .and_where(Expr::col(id("kind")).eq("usage_debit"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ledger_entries_topup_key")
                    .table(id("ledger_entries"))
                    .col(id("top_up_id"))
                    .unique()
                    .and_where(Expr::col(id("kind")).eq("topup"))
                    .and_where(Expr::col(id("top_up_id")).is_not_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("ledger_entries_wallet_idx")
                    .table(id("ledger_entries"))
                    .col(id("wallet_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("ledger_entries")?), text: "Append-only. The wallet balance is the sum of this table; correcting an entry means adding a reversal, never an UPDATE." }).await?;

        manager
            .create_table(
                Table::create()
                    .table(id("budget_rules"))
                    .col(uuid_primary_key())
                    .col(
                        ColumnDef::new(id("workspace_id"))
                            .uuid()
                            .not_null()
                            .unique_key(),
                    )
                    .col(ColumnDef::new(id("limit_pesewas")).big_integer().not_null())
                    .col(
                        ColumnDef::new(id("action"))
                            .custom(id("budget_action"))
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("notified_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("triggered_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("budget_rules_workspace_id_fkey")
                            .from(id("budget_rules"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "budget_rules",
            "budget_rules_limit_pesewas_check",
            "limit_pesewas > 0",
        )
        .await?;
        update_trigger(manager, "budget_rules", "budget_rules_set_updated_at").await?;
        for (table, policy) in [
            ("top_ups", "top_ups_in_scope"),
            ("ledger_entries", "ledger_entries_in_scope"),
            ("budget_rules", "budget_rules_in_scope"),
        ] {
            tenant_policy(manager, table, policy).await?;
        }
        let app = PgIdent::new("ryokai_app")?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert, Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("ledger_entries")?],
                roles: vec![app.clone()],
            },
        )
        .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Update],
                tables: vec![PgIdent::new("wallets")?, PgIdent::new("top_ups")?],
                roles: vec![app.clone()],
            },
        )
        .await?;
        for (table, columns) in [
            (
                "wallets",
                vec!["low_balance_threshold_pesewas", "updated_at"],
            ),
            ("top_ups", vec!["account_hint", "updated_at"]),
        ] {
            grant_columns(
                manager,
                &ColumnGrantSpec {
                    privilege: Privilege::Update,
                    table: PgIdent::new(table)?,
                    columns: columns
                        .into_iter()
                        .map(PgIdent::new)
                        .collect::<Result<_, _>>()?,
                    roles: vec![app.clone()],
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
