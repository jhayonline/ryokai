use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{
        Alias, ConditionalStatement, Expr, Index, IndexOrder, Table, extension::postgres::Type,
    },
};

use crate::{
    identifiers::PgIdent,
    postgres::{
        CheckConstraintSpec, TriggerEvent, TriggerSpec, TriggerTiming, add_check_constraint,
        create_trigger, forward_only,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

fn id(name: &'static str) -> Alias {
    Alias::new(name)
}

fn uuid_primary_key() -> ColumnDef {
    let mut column = ColumnDef::new(id("id"));
    column
        .uuid()
        .not_null()
        .primary_key()
        .default(Expr::cust("gen_random_uuid()"));
    column
}

fn timestamp(name: &'static str) -> ColumnDef {
    let mut column = ColumnDef::new(id(name));
    column
        .timestamp_with_time_zone()
        .not_null()
        .default(Expr::cust("now()"));
    column
}

fn user_foreign_key(table: &'static str) -> ForeignKeyCreateStatement {
    ForeignKey::create()
        .name(format!("{table}_user_id_fkey"))
        .from(id(table), id("user_id"))
        .to(id("users"), id("id"))
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned()
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_type(
                Type::create()
                    .as_enum(id("session_revocation_reason"))
                    .values([
                        id("signed_out"),
                        id("password_changed"),
                        id("membership_removed"),
                        id("refresh_token_reuse"),
                        id("administrative"),
                    ])
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("user_credentials"))
                    .col(
                        ColumnDef::new(id("user_id"))
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(id("password_hash")).text().not_null())
                    .col(timestamp("password_changed_at"))
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .foreign_key(&mut user_foreign_key("user_credentials"))
                    .to_owned(),
            )
            .await?;
        create_trigger(
            manager,
            &TriggerSpec {
                name: PgIdent::new("user_credentials_set_updated_at")?,
                table: PgIdent::new("user_credentials")?,
                timing: TriggerTiming::Before,
                event: TriggerEvent::Update,
                function: PgIdent::new("set_updated_at")?,
            },
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("sessions"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("user_id")).uuid().not_null())
                    .col(ColumnDef::new(id("user_agent")).text())
                    .col(ColumnDef::new(id("ip_address")).text())
                    .col(timestamp("created_at"))
                    .col(timestamp("last_used_at"))
                    .col(ColumnDef::new(id("revoked_at")).timestamp_with_time_zone())
                    .col(
                        ColumnDef::new(id("revoked_reason"))
                            .custom(id("session_revocation_reason")),
                    )
                    .foreign_key(&mut user_foreign_key("sessions"))
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("sessions")?,
                name: PgIdent::new("sessions_revocation_complete")?,
                expression: "(revoked_at IS NULL) = (revoked_reason IS NULL)",
            },
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("sessions_user_idx")
                    .table(id("sessions"))
                    .col(id("user_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("sessions_live_idx")
                    .table(id("sessions"))
                    .col(id("id"))
                    .and_where(Expr::col(id("revoked_at")).is_null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("refresh_tokens"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("session_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("token_hash"))
                            .binary()
                            .not_null()
                            .unique_key(),
                    )
                    .col(timestamp("issued_at"))
                    .col(
                        ColumnDef::new(id("expires_at"))
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("consumed_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("replaced_by_id")).uuid())
                    .foreign_key(
                        ForeignKey::create()
                            .name("refresh_tokens_session_id_fkey")
                            .from(id("refresh_tokens"), id("session_id"))
                            .to(id("sessions"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("refresh_tokens_replaced_by_id_fkey")
                            .from(id("refresh_tokens"), id("replaced_by_id"))
                            .to(id("refresh_tokens"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("refresh_tokens")?,
                name: PgIdent::new("refresh_tokens_expiry_after_issue")?,
                expression: "expires_at > issued_at",
            },
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("refresh_tokens_session_idx")
                    .table(id("refresh_tokens"))
                    .col(id("session_id"))
                    .col((id("issued_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("email_verification_tokens"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("user_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("token_hash"))
                            .binary()
                            .not_null()
                            .unique_key(),
                    )
                    .col(
                        ColumnDef::new(id("expires_at"))
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("consumed_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .foreign_key(&mut user_foreign_key("email_verification_tokens"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("email_verification_tokens_user_idx")
                    .table(id("email_verification_tokens"))
                    .col(id("user_id"))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("password_reset_tokens"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("user_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("token_hash"))
                            .binary()
                            .not_null()
                            .unique_key(),
                    )
                    .col(
                        ColumnDef::new(id("expires_at"))
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("consumed_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .col(ColumnDef::new(id("redeemed_ip")).text())
                    .foreign_key(&mut user_foreign_key("password_reset_tokens"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("password_reset_tokens_user_idx")
                    .table(id("password_reset_tokens"))
                    .col(id("user_id"))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
