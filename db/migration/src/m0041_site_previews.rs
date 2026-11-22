use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::{
        create_enum, default_table_select, id, timestamp, uuid_primary_key, worker_role,
    },
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, PolicyCommand, PolicySpec,
        Privilege, add_check_constraint, comment_on, create_policy, enable_rls, forward_only,
        grant_table, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_enum(
            manager,
            "preview_status",
            &["queued", "capturing", "captured", "failed"],
        )
        .await?;
        manager
            .create_table(
                Table::create()
                    .table(id("site_previews"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(ColumnDef::new(id("deployment_id")).uuid())
                    .col(
                        ColumnDef::new(id("status"))
                            .custom(id("preview_status"))
                            .not_null()
                            .default("queued"),
                    )
                    .col(ColumnDef::new(id("object_key")).text())
                    .col(ColumnDef::new(id("width")).integer())
                    .col(ColumnDef::new(id("height")).integer())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(timestamp("requested_at"))
                    .col(ColumnDef::new(id("started_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("captured_at")).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("site_previews_workspace_id_fkey")
                            .from(id("site_previews"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("site_previews_environment_fk")
                            .from(id("site_previews"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("site_previews_deployment_fk")
                            .from(id("site_previews"), id("deployment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("deployments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "site_previews_captured_has_an_image",
                "status <> 'captured' OR (object_key IS NOT NULL AND captured_at IS NOT NULL AND width > 0 AND height > 0)",
            ),
            (
                "site_previews_failure_has_a_reason",
                "status <> 'failed' OR failure_reason IS NOT NULL",
            ),
            (
                "site_previews_object_key_shape",
                "object_key IS NULL OR object_key ~ '^previews/[0-9a-f-]{36}/[0-9a-f-]{36}\\.webp$'",
            ),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("site_previews")?,
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }
        // A deployment is pictured once, however often `lens` notices it.
        manager
            .create_index(
                Index::create()
                    .name("site_previews_once_per_deployment")
                    .table(id("site_previews"))
                    .col(id("deployment_id"))
                    .unique()
                    .and_where(Expr::col(id("deployment_id")).is_not_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("site_previews_latest_idx")
                    .table(id("site_previews"))
                    .col(id("environment_id"))
                    .col((id("captured_at"), IndexOrder::Desc))
                    .and_where(Expr::cust("status = 'captured'"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("site_previews_waiting_idx")
                    .table(id("site_previews"))
                    .col(id("requested_at"))
                    .and_where(Expr::cust("status = 'queued'"))
                    .to_owned(),
            )
            .await?;

        enable_rls(manager, &PgIdent::new("site_previews")?).await?;
        // The web tier can see its workspace's pictures and ask for a new one, and
        // nothing else: it cannot write an image, a status or a failure.
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("site_previews_in_scope")?,
                table: PgIdent::new("site_previews")?,
                command: PolicyCommand::All,
                roles: Vec::new(),
                using_expression: Some("workspace_id = current_workspace_id()"),
                check_expression: Some(
                    "workspace_id = current_workspace_id() AND status = 'queued' AND object_key IS NULL AND deployment_id IS NULL",
                ),
            },
        )
        .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("site_previews")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;

        let lens = worker_role(manager, "ryokai_lens").await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: ["workspaces", "projects", "environments", "deployments"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![lens.clone()],
            },
        )
        .await?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Insert, Privilege::Update],
                tables: vec![PgIdent::new("site_previews")?],
                roles: vec![lens.clone()],
            },
        )
        .await?;
        default_table_select(manager, lens.clone()).await?;

        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("site_previews")?), text: "Pictures of a live site's first screen, shown on the project page and in the project list. The web tier asks for one; lens takes it in a credential-less browser and records the result." }).await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Role(lens), text: "Queues and records site pictures. Reads deployments and environments; writes site_previews only; cannot touch money, secrets, members or revisions." }).await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
