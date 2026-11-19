use crate::{
    identifiers::PgIdent,
    migration_support::{create_enum, id, tenant_policy, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_columns, grant_table, revoke_table,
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
        create_enum(manager, "notification_channel", &["email", "sms"]).await?;
        manager
            .create_table(
                Table::create()
                    .table(id("notifications"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("kind")).text().not_null())
                    .col(
                        ColumnDef::new(id("channel"))
                            .custom(id("notification_channel"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("payload"))
                            .json_binary()
                            .not_null()
                            .default(Expr::cust("'{}'::jsonb")),
                    )
                    .col(timestamp("created_at"))
                    .col(ColumnDef::new(id("sent_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("failed_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .foreign_key(
                        ForeignKey::create()
                            .name("notifications_workspace_id_fkey")
                            .from(id("notifications"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "notifications_not_both_outcomes",
                "sent_at IS NULL OR failed_at IS NULL",
            ),
            (
                "notifications_failure_has_a_reason",
                "failed_at IS NULL OR failure_reason IS NOT NULL",
            ),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("notifications")?,
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("notifications_unsent_idx")
                    .table(id("notifications"))
                    .col(id("created_at"))
                    .and_where(Expr::col(id("sent_at")).is_null())
                    .and_where(Expr::col(id("failed_at")).is_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("notifications_workspace_idx")
                    .table(id("notifications"))
                    .col(id("workspace_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        tenant_policy(manager, "notifications", "notifications_in_scope").await?;
        let app = PgIdent::new("ryokai_app")?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert, Privilege::Delete, Privilege::Update],
                tables: vec![PgIdent::new("notifications")?],
                roles: vec![app.clone()],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("notifications")?,
                columns: ["sent_at", "failed_at", "failure_reason"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![app],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Insert],
                tables: vec![PgIdent::new("notifications")?],
                roles: vec![PgIdent::new("ryokai_treasury")?],
            },
        )
        .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("notifications")?), text: "An outbox. The treasury appends what needs saying; the web tier, which holds the mail credentials, sends it." }).await
    }
    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
