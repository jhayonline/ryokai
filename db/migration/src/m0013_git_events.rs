use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::{id, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_table, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(id("git_events"))
                    .col(uuid_primary_key())
                    .col(
                        ColumnDef::new(id("provider"))
                            .custom(id("git_provider"))
                            .not_null()
                            .default("github"),
                    )
                    .col(ColumnDef::new(id("event_name")).text().not_null())
                    .col(ColumnDef::new(id("delivery_id")).text().not_null())
                    .col(ColumnDef::new(id("installation_id")).text().not_null())
                    .col(ColumnDef::new(id("repository_id")).text().not_null())
                    .col(ColumnDef::new(id("full_name")).text().not_null())
                    .col(ColumnDef::new(id("branch")).text().not_null().default(""))
                    .col(
                        ColumnDef::new(id("commit_sha"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(
                        ColumnDef::new(id("commit_message"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(timestamp("received_at"))
                    .col(ColumnDef::new(id("processed_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("outcome")).text())
                    .index(
                        Index::create()
                            .name("git_events_delivery_key")
                            .col(id("provider"))
                            .col(id("delivery_id"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("git_events")?,
                name: PgIdent::new("git_events_commit_shape")?,
                expression: "commit_sha = '' OR commit_sha ~ '^[0-9a-f]{40}$'",
            },
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("git_events_unprocessed_idx")
                    .table(id("git_events"))
                    .col(id("received_at"))
                    .and_where(Expr::col(id("processed_at")).is_null())
                    .to_owned(),
            )
            .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert],
                tables: vec![PgIdent::new("git_events")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("git_events")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Update],
                tables: vec![PgIdent::new("git_events")?],
                roles: vec![PgIdent::new("ryokai_forge")?],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert],
                tables: vec![PgIdent::new("deployments")?],
                roles: vec![PgIdent::new("ryokai_forge")?],
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("git_events")?),
                text: "Verified webhook deliveries. The web tier appends; the builder matches them to environments.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
