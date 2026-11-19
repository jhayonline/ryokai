use crate::{
    identifiers::PgIdent,
    migration_support::{id, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_table, revoke_table,
    },
};
use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, Table},
};

#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(id("payment_events"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("provider")).text().not_null())
                    .col(ColumnDef::new(id("delivery_id")).text().not_null())
                    .col(ColumnDef::new(id("event_name")).text().not_null())
                    .col(ColumnDef::new(id("provider_reference")).text().not_null())
                    .col(ColumnDef::new(id("provider_status")).text().not_null())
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
                    .col(ColumnDef::new(id("channel")).text().not_null().default(""))
                    .col(ColumnDef::new(id("account_hint")).text())
                    .col(ColumnDef::new(id("payload")).json_binary().not_null())
                    .col(timestamp("received_at"))
                    .col(ColumnDef::new(id("processed_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("outcome")).text())
                    .index(
                        Index::create()
                            .name("payment_events_delivery_key")
                            .col(id("provider"))
                            .col(id("delivery_id"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            ("payment_events_amount_pesewas_check", "amount_pesewas >= 0"),
            ("payment_events_fee_pesewas_check", "fee_pesewas >= 0"),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("payment_events")?,
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("payment_events_unprocessed_idx")
                    .table(id("payment_events"))
                    .col(id("received_at"))
                    .and_where(Expr::col(id("processed_at")).is_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("payment_events_reference_idx")
                    .table(id("payment_events"))
                    .col(id("provider"))
                    .col(id("provider_reference"))
                    .to_owned(),
            )
            .await?;
        let app = PgIdent::new("ryokai_app")?;
        let treasury = PgIdent::new("ryokai_treasury")?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert],
                tables: vec![PgIdent::new("payment_events")?, PgIdent::new("top_ups")?],
                roles: vec![app.clone()],
            },
        )
        .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("payment_events")?],
                roles: vec![app],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Update],
                tables: vec![PgIdent::new("payment_events")?],
                roles: vec![treasury],
            },
        )
        .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("payment_events")?), text: "Signature-verified webhook deliveries. The web tier appends; the treasury settles them. The raw payload is kept for disputes." }).await
    }
    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
