use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{
        Alias, ConditionalStatement, Expr, Index, Table, extension::postgres::Type,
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

async fn add_update_trigger(manager: &SchemaManager<'_>, table: &'static str) -> Result<(), DbErr> {
    let trigger = match table {
        "projects" => "projects_set_updated_at",
        "git_sources" => "git_sources_set_updated_at",
        "environments" => "environments_set_updated_at",
        _ => unreachable!(),
    };
    create_trigger(
        manager,
        &TriggerSpec {
            name: PgIdent::new(trigger)?,
            table: PgIdent::new(table)?,
            timing: TriggerTiming::Before,
            event: TriggerEvent::Update,
            function: PgIdent::new("set_updated_at")?,
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for (name, values) in [
            ("git_provider", vec!["github"]),
            ("environment_kind", vec!["production", "preview"]),
            (
                "environment_status",
                vec![
                    "created",
                    "deploying",
                    "running",
                    "sleeping",
                    "suspended",
                    "failed",
                    "archived",
                ],
            ),
        ] {
            manager
                .create_type(
                    Type::create()
                        .as_enum(id(name))
                        .values(values.into_iter().map(id))
                        .to_owned(),
                )
                .await?;
        }

        manager
            .create_table(
                Table::create()
                    .table(id("projects"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("name")).text().not_null())
                    .col(ColumnDef::new(id("slug")).text().not_null())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .col(ColumnDef::new(id("deleted_at")).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("projects_workspace_id_fkey")
                            .from(id("projects"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            (
                "projects_name_check",
                "length(btrim(name)) BETWEEN 1 AND 80",
            ),
            (
                "projects_slug_format",
                "slug ~ '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?$'",
            ),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("projects")?,
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }
        add_update_trigger(manager, "projects").await?;
        manager
            .create_index(
                Index::create()
                    .name("projects_workspace_slug_key")
                    .table(id("projects"))
                    .col(id("workspace_id"))
                    .col(id("slug"))
                    .unique()
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("git_sources"))
                    .col(uuid_primary_key())
                    .col(
                        ColumnDef::new(id("project_id"))
                            .uuid()
                            .not_null()
                            .unique_key(),
                    )
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("provider"))
                            .custom(id("git_provider"))
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("installation_id")).text().not_null())
                    .col(ColumnDef::new(id("repository_id")).text().not_null())
                    .col(ColumnDef::new(id("repository_full_name")).text().not_null())
                    .col(ColumnDef::new(id("default_branch")).text().not_null())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("git_sources_project_id_fkey")
                            .from(id("git_sources"), id("project_id"))
                            .to(id("projects"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("git_sources_workspace_id_fkey")
                            .from(id("git_sources"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        add_update_trigger(manager, "git_sources").await?;
        manager
            .create_index(
                Index::create()
                    .name("git_sources_workspace_idx")
                    .table(id("git_sources"))
                    .col(id("workspace_id"))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("git_sources_repository_idx")
                    .table(id("git_sources"))
                    .col(id("provider"))
                    .col(id("repository_id"))
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("environments"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("project_id")).uuid().not_null())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("name")).text().not_null())
                    .col(
                        ColumnDef::new(id("kind"))
                            .custom(id("environment_kind"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("status"))
                            .custom(id("environment_status"))
                            .not_null()
                            .default("created"),
                    )
                    .col(ColumnDef::new(id("branch")).text().not_null())
                    .col(
                        ColumnDef::new(id("root_directory"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(ColumnDef::new(id("region")).text().not_null())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .col(ColumnDef::new(id("deleted_at")).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("environments_project_id_fkey")
                            .from(id("environments"), id("project_id"))
                            .to(id("projects"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("environments_workspace_id_fkey")
                            .from(id("environments"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("environments")?,
                name: PgIdent::new("environments_name_format")?,
                expression: "name ~ '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?$'",
            },
        )
        .await?;
        add_update_trigger(manager, "environments").await?;
        manager
            .create_index(
                Index::create()
                    .name("environments_project_name_key")
                    .table(id("environments"))
                    .col(id("project_id"))
                    .col(id("name"))
                    .unique()
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("environments_one_production_per_project")
                    .table(id("environments"))
                    .col(id("project_id"))
                    .unique()
                    .and_where(Expr::col(id("kind")).eq("production"))
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        for (name, column) in [
            ("environments_workspace_idx", "workspace_id"),
            ("environments_status_idx", "status"),
        ] {
            manager
                .create_index(
                    Index::create()
                        .name(name)
                        .table(id("environments"))
                        .col(id(column))
                        .and_where(Expr::col(id("deleted_at")).is_null())
                        .to_owned(),
                )
                .await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
