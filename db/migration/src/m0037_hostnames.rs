use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::{create_enum, id, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, NullsFirstIndexSpec, PolicyCommand,
        PolicySpec, add_check_constraint, comment_on, create_nulls_first_index, create_policy,
        enable_rls, forward_only,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

async fn check(
    manager: &SchemaManager<'_>,
    name: &'static str,
    expression: &'static str,
) -> Result<(), DbErr> {
    add_check_constraint(
        manager,
        &CheckConstraintSpec {
            table: PgIdent::new("hostnames")?,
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
            "verification_status",
            &["pending", "verified", "failed"],
        )
        .await?;
        create_enum(
            manager,
            "certificate_status",
            &["none", "issuing", "issued", "failed"],
        )
        .await?;
        manager
            .create_table(
                Table::create()
                    .table(id("hostnames"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(ColumnDef::new(id("hostname")).text().not_null())
                    .col(ColumnDef::new(id("verification_token")).text().not_null())
                    .col(
                        ColumnDef::new(id("verification"))
                            .custom(id("verification_status"))
                            .not_null()
                            .default("pending"),
                    )
                    .col(
                        ColumnDef::new(id("certificate"))
                            .custom(id("certificate_status"))
                            .not_null()
                            .default("none"),
                    )
                    .col(
                        ColumnDef::new(id("primary"))
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .col(ColumnDef::new(id("verified_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("last_checked_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .col(ColumnDef::new(id("deleted_at")).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("hostnames_workspace_id_fkey")
                            .from(id("hostnames"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("hostnames_environment_fk")
                            .from(id("hostnames"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "hostnames_hostname_check",
                "hostname ~ '^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+$'",
            ),
            ("hostnames_hostname_check1", "length(hostname) <= 253"),
            (
                "hostnames_verified_has_a_time",
                "(verification = 'verified') <= (verified_at IS NOT NULL)",
            ),
            (
                "hostnames_certificate_follows_verification",
                "certificate = 'none' OR verification = 'verified'",
            ),
        ] {
            check(manager, name, expression).await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("hostnames_one_live_claim")
                    .table(id("hostnames"))
                    .col(id("hostname"))
                    .unique()
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("hostnames_one_primary_per_environment")
                    .table(id("hostnames"))
                    .col(id("environment_id"))
                    .unique()
                    .and_where(Expr::col(id("primary")).eq(true))
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("hostnames_environment_idx")
                    .table(id("hostnames"))
                    .col(id("environment_id"))
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        create_nulls_first_index(
            manager,
            &NullsFirstIndexSpec {
                name: PgIdent::new("hostnames_awaiting_idx")?,
                table: PgIdent::new("hostnames")?,
                column: PgIdent::new("last_checked_at")?,
                predicate: Some("verification = 'pending' AND deleted_at IS NULL"),
            },
        )
        .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("hostnames")?), text: "A customer's own domain claimed for one environment, with its proof of ownership and its certificate tracked separately because they fail for different reasons." }).await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Column { table: PgIdent::new("hostnames")?, column: PgIdent::new("verification_token")? }, text: "The TXT value at _ryokai-challenge. Generated once and never rotated, so a slow registrar cannot invalidate a record the customer has already added." }).await?;
        enable_rls(manager, &PgIdent::new("hostnames")?).await?;
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("hostnames_in_scope")?,
                table: PgIdent::new("hostnames")?,
                command: PolicyCommand::All,
                roles: Vec::new(),
                using_expression: Some("workspace_id = current_workspace_id()"),
                check_expression: Some(
                    "workspace_id = current_workspace_id() AND verification IN ('pending', 'failed') AND certificate = 'none'",
                ),
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
