use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{Alias, Expr, Table},
};

use crate::{
    identifiers::PgIdent,
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, TriggerEvent, TriggerSpec, TriggerTiming,
        add_check_constraint, comment_on, create_trigger, forward_only,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

fn id(name: &'static str) -> Alias {
    Alias::new(name)
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(id("wallets"))
                    .col(
                        ColumnDef::new(id("id"))
                            .uuid()
                            .not_null()
                            .primary_key()
                            .default(Expr::cust("gen_random_uuid()")),
                    )
                    .col(
                        ColumnDef::new(id("workspace_id"))
                            .uuid()
                            .not_null()
                            .unique_key(),
                    )
                    .col(
                        ColumnDef::new(id("currency"))
                            .text()
                            .not_null()
                            .default("GHS"),
                    )
                    .col(
                        ColumnDef::new(id("balance_pesewas"))
                            .big_integer()
                            .not_null()
                            .default(0),
                    )
                    .col(
                        ColumnDef::new(id("low_balance_threshold_pesewas"))
                            .big_integer()
                            .not_null()
                            .default(0),
                    )
                    .col(ColumnDef::new(id("balance_reconciled_at")).timestamp_with_time_zone())
                    .col(
                        ColumnDef::new(id("created_at"))
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::cust("now()")),
                    )
                    .col(
                        ColumnDef::new(id("updated_at"))
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::cust("now()")),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("wallets_workspace_id_fkey")
                            .from(id("wallets"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "wallets_low_balance_threshold_pesewas_check",
                "low_balance_threshold_pesewas >= 0",
            ),
            ("wallets_currency_shape", "currency ~ '^[A-Z]{3}$'"),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("wallets")?,
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }
        create_trigger(
            manager,
            &TriggerSpec {
                name: PgIdent::new("wallets_set_updated_at")?,
                table: PgIdent::new("wallets")?,
                timing: TriggerTiming::Before,
                event: TriggerEvent::Update,
                function: PgIdent::new("set_updated_at")?,
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("wallets")?,
                    column: PgIdent::new("balance_pesewas")?,
                },
                text: "Integer pesewas. May go slightly negative: the minute of usage that crosses zero is still owed.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
