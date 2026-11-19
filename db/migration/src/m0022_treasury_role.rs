use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, worker_role},
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on,
        forward_only, grant_columns, grant_table,
    },
};
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

async fn cols(
    manager: &SchemaManager<'_>,
    table: &'static str,
    columns: &'static [&'static str],
    role: &PgIdent,
) -> Result<(), DbErr> {
    grant_columns(
        manager,
        &ColumnGrantSpec {
            privilege: Privilege::Update,
            table: PgIdent::new(table)?,
            columns: columns
                .iter()
                .copied()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
            roles: vec![role.clone()],
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_treasury").await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: [
                    "workspaces",
                    "members",
                    "users",
                    "projects",
                    "environments",
                    "usage_ticks",
                    "budget_rules",
                    "top_ups",
                    "wallets",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
                roles: vec![role.clone()],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Insert],
                tables: vec![
                    PgIdent::new("ledger_entries")?,
                    PgIdent::new("audit_log_entries")?,
                ],
                roles: vec![role.clone()],
            },
        )
        .await?;
        cols(
            manager,
            "wallets",
            &[
                "balance_pesewas",
                "unsettled_micropesewas",
                "usage_settled_through",
                "balance_reconciled_at",
                "low_balance_notified_at",
                "suspended_at",
                "updated_at",
            ],
            &role,
        )
        .await?;
        cols(
            manager,
            "top_ups",
            &[
                "status",
                "settled_at",
                "failure_reason",
                "fee_pesewas",
                "account_hint",
                "updated_at",
            ],
            &role,
        )
        .await?;
        cols(manager, "environments", &["status", "updated_at"], &role).await?;
        cols(
            manager,
            "budget_rules",
            &["notified_at", "triggered_at", "updated_at"],
            &role,
        )
        .await?;
        default_table_select(manager, role.clone()).await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Role(role), text: "Settles usage into debits, credits confirmed payments, enforces limits and suspends on zero. Appends to the ledger and can never edit it." }).await
    }
    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
