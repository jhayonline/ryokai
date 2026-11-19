use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{
        Alias, ConditionalStatement, Expr, Index, Table, extension::postgres::Type,
    },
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

fn uuid_primary_key(name: &'static str) -> ColumnDef {
    let mut column = ColumnDef::new(id(name));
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

async fn updated_at_trigger(manager: &SchemaManager<'_>, table: &'static str) -> Result<(), DbErr> {
    create_trigger(
        manager,
        &TriggerSpec {
            name: PgIdent::new(match table {
                "workspaces" => "workspaces_set_updated_at",
                "users" => "users_set_updated_at",
                "members" => "members_set_updated_at",
                _ => unreachable!(),
            })?,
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
        manager
            .create_type(
                Type::create()
                    .as_enum(id("workspace_status"))
                    .values([id("active"), id("suspended"), id("closed")])
                    .to_owned(),
            )
            .await?;
        manager
            .create_type(
                Type::create()
                    .as_enum(id("member_role"))
                    .values([
                        id("observer"),
                        id("engineer"),
                        id("maintainer"),
                        id("owner"),
                    ])
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("workspaces"))
                    .col(uuid_primary_key("id"))
                    .col(ColumnDef::new(id("name")).text().not_null())
                    .col(ColumnDef::new(id("slug")).text().not_null().unique_key())
                    .col(
                        ColumnDef::new(id("status"))
                            .custom(id("workspace_status"))
                            .not_null()
                            .default("active"),
                    )
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .col(ColumnDef::new(id("deleted_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("workspaces")?,
                name: PgIdent::new("workspaces_name_check")?,
                expression: "length(btrim(name)) BETWEEN 1 AND 80",
            },
        )
        .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("workspaces")?,
                name: PgIdent::new("workspaces_slug_format")?,
                expression: "slug ~ '^[a-z0-9]([a-z0-9-]{0,38}[a-z0-9])?$'",
            },
        )
        .await?;
        updated_at_trigger(manager, "workspaces").await?;
        manager
            .create_index(
                Index::create()
                    .name("workspaces_active_idx")
                    .table(id("workspaces"))
                    .col(id("id"))
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("users"))
                    .col(uuid_primary_key("id"))
                    .col(ColumnDef::new(id("email")).text().not_null())
                    .col(ColumnDef::new(id("name")).text().not_null())
                    .col(ColumnDef::new(id("email_verified_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .col(ColumnDef::new(id("deleted_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            ("users_name_check", "length(btrim(name)) BETWEEN 1 AND 80"),
            ("users_email_lowercase", "email = lower(email)"),
            (
                "users_email_shape",
                "email ~ '^[^@[:space:]]+@[^@[:space:]]+\\.[^@[:space:]]+$'",
            ),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: PgIdent::new("users")?,
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }
        updated_at_trigger(manager, "users").await?;
        manager
            .create_index(
                Index::create()
                    .name("users_email_key")
                    .table(id("users"))
                    .col(id("email"))
                    .unique()
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("members"))
                    .col(uuid_primary_key("id"))
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("user_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("role"))
                            .custom(id("member_role"))
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("invited_by_user_id")).uuid())
                    .col(ColumnDef::new(id("accepted_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("members_workspace_id_fkey")
                            .from(id("members"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("members_user_id_fkey")
                            .from(id("members"), id("user_id"))
                            .to(id("users"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("members_invited_by_user_id_fkey")
                            .from(id("members"), id("invited_by_user_id"))
                            .to(id("users"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .index(
                        Index::create()
                            .name("members_workspace_user_key")
                            .col(id("workspace_id"))
                            .col(id("user_id"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        updated_at_trigger(manager, "members").await?;
        for (name, column) in [
            ("members_workspace_idx", "workspace_id"),
            ("members_user_idx", "user_id"),
        ] {
            manager
                .create_index(
                    Index::create()
                        .name(name)
                        .table(id("members"))
                        .col(id(column))
                        .to_owned(),
                )
                .await?;
        }
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("members")?),
                text: "A user's place in a workspace. The \"at least one owner\" invariant is enforced in the application, not by a constraint.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
