use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{Alias, ConditionalStatement, Expr, Index, IndexOrder, Table},
};

use crate::{
    identifiers::PgIdent,
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, revoke_table,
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
                    .table(id("audit_log_entries"))
                    .col(
                        ColumnDef::new(id("id"))
                            .uuid()
                            .not_null()
                            .primary_key()
                            .default(Expr::cust("gen_random_uuid()")),
                    )
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("actor_user_id")).uuid())
                    .col(ColumnDef::new(id("action")).text().not_null())
                    .col(ColumnDef::new(id("subject_type")).text().not_null())
                    .col(ColumnDef::new(id("subject_id")).uuid())
                    .col(ColumnDef::new(id("before")).json_binary())
                    .col(ColumnDef::new(id("after")).json_binary())
                    .col(ColumnDef::new(id("ip_address")).text())
                    .col(ColumnDef::new(id("user_agent")).text())
                    .col(
                        ColumnDef::new(id("created_at"))
                            .timestamp_with_time_zone()
                            .not_null()
                            .default(Expr::cust("now()")),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("audit_log_entries_workspace_id_fkey")
                            .from(id("audit_log_entries"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("audit_log_entries_actor_user_id_fkey")
                            .from(id("audit_log_entries"), id("actor_user_id"))
                            .to(id("users"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("audit_log_entries")?,
                name: PgIdent::new("audit_log_entries_action_check")?,
                expression: "action ~ '^[a-z_]+\\.[a-z_]+$'",
            },
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("audit_log_entries_workspace_idx")
                    .table(id("audit_log_entries"))
                    .col(id("workspace_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("audit_log_entries_subject_idx")
                    .table(id("audit_log_entries"))
                    .col(id("subject_type"))
                    .col(id("subject_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("audit_log_entries_actor_idx")
                    .table(id("audit_log_entries"))
                    .col(id("actor_user_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .and_where(Expr::col(id("actor_user_id")).is_not_null())
                    .to_owned(),
            )
            .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("audit_log_entries")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("audit_log_entries")?),
                text: "Append-only. The application role holds INSERT and SELECT only; UPDATE and DELETE are revoked.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
