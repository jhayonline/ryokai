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
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        UniqueConstraintSpec, add_check_constraint, add_unique_constraint, comment_on,
        forward_only, revoke_table,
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
            "deployment_status",
            &[
                "queued",
                "detecting",
                "building",
                "publishing",
                "releasing",
                "live",
                "failed",
                "cancelled",
            ],
        )
        .await?;
        create_enum(
            manager,
            "deployment_trigger",
            &["push", "manual", "rollback", "api"],
        )
        .await?;
        create_enum(manager, "builder", &["buildpack", "dockerfile"]).await?;
        create_enum(
            manager,
            "framework",
            &[
                "nextjs",
                "nuxt",
                "laravel",
                "django",
                "rails",
                "go",
                "node",
                "static",
                "dockerfile",
                "unknown",
            ],
        )
        .await?;
        create_enum(manager, "log_stream", &["stdout", "stderr", "platform"]).await?;

        manager
            .create_table(
                Table::create()
                    .table(id("github_installations"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("installation_id")).text().not_null())
                    .col(ColumnDef::new(id("account_login")).text().not_null())
                    .col(ColumnDef::new(id("account_type")).text().not_null())
                    .col(ColumnDef::new(id("connected_by_user_id")).uuid())
                    .col(ColumnDef::new(id("suspended_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("removed_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("github_installations_workspace_id_fkey")
                            .from(id("github_installations"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("github_installations_connected_by_user_id_fkey")
                            .from(id("github_installations"), id("connected_by_user_id"))
                            .to(id("users"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .index(
                        Index::create()
                            .name("github_installations_workspace_key")
                            .col(id("workspace_id"))
                            .col(id("installation_id"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "github_installations",
            "github_installations_id_numeric",
            "installation_id ~ '^[0-9]+$'",
        )
        .await?;
        check(
            manager,
            "github_installations",
            "github_installations_account_type",
            "account_type IN ('User', 'Organization')",
        )
        .await?;
        update_trigger(
            manager,
            "github_installations",
            "github_installations_set_updated_at",
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("github_installations_installation_idx")
                    .table(id("github_installations"))
                    .col(id("installation_id"))
                    .and_where(Expr::col(id("removed_at")).is_null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("deployments"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("trigger"))
                            .custom(id("deployment_trigger"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("status"))
                            .custom(id("deployment_status"))
                            .not_null()
                            .default("queued"),
                    )
                    .col(ColumnDef::new(id("source_branch")).text().not_null())
                    .col(
                        ColumnDef::new(id("source_commit"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(
                        ColumnDef::new(id("source_message"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(
                        ColumnDef::new(id("builder"))
                            .custom(id("builder"))
                            .not_null()
                            .default("buildpack"),
                    )
                    .col(
                        ColumnDef::new(id("framework"))
                            .custom(id("framework"))
                            .not_null()
                            .default("unknown"),
                    )
                    .col(
                        ColumnDef::new(id("root_directory"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(ColumnDef::new(id("artifact_id")).uuid())
                    .col(ColumnDef::new(id("revision_id")).uuid())
                    .col(ColumnDef::new(id("job_name")).text())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(timestamp("queued_at"))
                    .col(ColumnDef::new(id("started_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("finished_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("deployments_workspace_id_fkey")
                            .from(id("deployments"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("deployments_environment_fk")
                            .from(id("deployments"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("deployments_artifact_fk")
                            .from(id("deployments"), id("artifact_id"))
                            .from_col(id("workspace_id"))
                            .to(id("artifacts"), id("id"))
                            .to_col(id("workspace_id")),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("deployments_revision_fk")
                            .from(id("deployments"), id("revision_id"))
                            .from_col(id("workspace_id"))
                            .to(id("revisions"), id("id"))
                            .to_col(id("workspace_id")),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "deployments_commit_shape",
                "source_commit = '' OR source_commit ~ '^[0-9a-f]{40}$'",
            ),
            (
                "deployments_finished_after_started",
                "finished_at IS NULL OR started_at IS NOT NULL",
            ),
            (
                "deployments_failure_has_a_reason",
                "status <> 'failed' OR failure_reason IS NOT NULL",
            ),
        ] {
            check(manager, "deployments", name, expression).await?;
        }
        update_trigger(manager, "deployments", "deployments_set_updated_at").await?;
        manager
            .create_index(
                Index::create()
                    .name("deployments_environment_idx")
                    .table(id("deployments"))
                    .col(id("environment_id"))
                    .col((id("queued_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("deployments_queued_idx")
                    .table(id("deployments"))
                    .col(id("queued_at"))
                    .and_where(Expr::col(id("status")).is_in([
                        "queued",
                        "detecting",
                        "building",
                        "publishing",
                    ]))
                    .to_owned(),
            )
            .await?;
        add_unique_constraint(
            manager,
            &UniqueConstraintSpec {
                table: PgIdent::new("deployments")?,
                name: PgIdent::new("deployments_id_workspace_key")?,
                columns: vec![PgIdent::new("id")?, PgIdent::new("workspace_id")?],
            },
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("deployment_log_lines"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("deployment_id")).uuid().not_null())
                    .col(ColumnDef::new(id("sequence")).integer().not_null())
                    .col(
                        ColumnDef::new(id("stream"))
                            .custom(id("log_stream"))
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("message")).text().not_null())
                    .col(timestamp("at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("deployment_log_lines_workspace_id_fkey")
                            .from(id("deployment_log_lines"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("deployment_log_lines_deployment_fk")
                            .from(id("deployment_log_lines"), id("deployment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("deployments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .index(
                        Index::create()
                            .name("deployment_log_lines_sequence_key")
                            .col(id("deployment_id"))
                            .col(id("sequence"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "deployment_log_lines",
            "deployment_log_lines_sequence_positive",
            "sequence >= 0",
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("deployment_log_lines_order_idx")
                    .table(id("deployment_log_lines"))
                    .col(id("deployment_id"))
                    .col(id("sequence"))
                    .to_owned(),
            )
            .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("deployment_log_lines")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("deployment_log_lines")?),
                text: "Append-only. Redaction happens before insert, so the stored log never contained the secret.",
            },
        )
        .await?;
        for (table, policy) in [
            ("github_installations", "github_installations_in_scope"),
            ("deployments", "deployments_in_scope"),
            ("deployment_log_lines", "deployment_log_lines_in_scope"),
        ] {
            tenant_policy(manager, table, policy).await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
