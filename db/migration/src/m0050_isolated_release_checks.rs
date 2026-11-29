use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::{id, tenant_policy, timestamp},
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_columns, grant_table, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

fn roles(names: &[&'static str]) -> Result<Vec<PgIdent>, DbErr> {
    names.iter().copied().map(PgIdent::new).collect()
}

/// A release's check gets data of its own, so that one that fails has changed nothing
/// the live app uses.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // No foreign keys, unlike every other table. A row says there may be a copy of a
        // customer's data to delete, and must outlive whatever it was made for.
        manager
            .create_table(
                Table::create()
                    .table(id("release_check_data"))
                    .col(
                        ColumnDef::new(id("deployment_id"))
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(ColumnDef::new(id("region")).text().not_null())
                    .col(timestamp("started_at"))
                    .col(ColumnDef::new(id("ready_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(ColumnDef::new(id("removed_at")).timestamp_with_time_zone())
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("release_check_data")?,
                name: PgIdent::new("release_check_data_ready_or_failed")?,
                expression: "ready_at IS NULL OR failure_reason IS NULL",
            },
        )
        .await?;
        tenant_policy(manager, "release_check_data", "release_check_data_in_scope").await?;

        manager
            .create_table(
                Table::create()
                    .table(id("release_check_variables"))
                    .col(
                        ColumnDef::new(id("environment_id"))
                            .uuid()
                            .not_null()
                            .primary_key(),
                    )
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("encrypted_values")).binary().not_null())
                    .col(timestamp("updated_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("release_check_variables_environment_fk")
                            .from(id("release_check_variables"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        tenant_policy(
            manager,
            "release_check_variables",
            "release_check_variables_in_scope",
        )
        .await?;

        // The web tier has no business with the copies. And every worker can read a new
        // table unless told otherwise, but only conductor has a use for these values.
        for (table, names, privileges) in [
            (
                "release_check_data",
                &["ryokai_app"][..],
                vec![
                    Privilege::Select,
                    Privilege::Insert,
                    Privilege::Update,
                    Privilege::Delete,
                ],
            ),
            (
                "release_check_variables",
                &[
                    "ryokai_forge",
                    "ryokai_releaser",
                    "ryokai_relay",
                    "ryokai_meter",
                    "ryokai_treasury",
                    "ryokai_warden",
                    "ryokai_steward",
                    "ryokai_lens",
                ][..],
                vec![Privilege::Select],
            ),
        ] {
            revoke_table(
                manager,
                &GrantSpec {
                    privileges,
                    tables: vec![PgIdent::new(table)?],
                    roles: roles(names)?,
                },
            )
            .await?;
        }

        for (table, privileges, names) in [
            (
                "release_check_data",
                vec![Privilege::Select, Privilege::Insert],
                &["ryokai_steward"][..],
            ),
            (
                "release_check_data",
                vec![Privilege::Select],
                &["ryokai_conductor", "ryokai_releaser"][..],
            ),
            (
                "release_check_variables",
                vec![Privilege::Select],
                &["ryokai_conductor"][..],
            ),
        ] {
            grant_table(
                manager,
                &GrantSpec {
                    privileges,
                    tables: vec![PgIdent::new(table)?],
                    roles: roles(names)?,
                },
            )
            .await?;
        }
        for (privilege, table, columns) in [
            (
                Privilege::Update,
                "release_check_data",
                &["ready_at", "failure_reason", "removed_at"][..],
            ),
            (
                Privilege::Select,
                "deployments",
                &["id", "status", "queued_at", "switched_at"][..],
            ),
        ] {
            grant_columns(
                manager,
                &ColumnGrantSpec {
                    privilege,
                    table: PgIdent::new(table)?,
                    columns: columns
                        .iter()
                        .copied()
                        .map(PgIdent::new)
                        .collect::<Result<_, _>>()?,
                    roles: roles(&["ryokai_steward"])?,
                },
            )
            .await?;
        }

        for (table, text) in [
            (
                "release_check_data",
                "The temporary databases and caches a release is checked with, in place of the real ones. Written before anything is created; removed_at is set once everything is deleted. No foreign keys, so that a copy of a customer's data is never forgotten.",
            ),
            (
                "release_check_variables",
                "Values used in place of an environment's own only while a release is checked, sealed as secret_bundles are. Not versioned: a check always uses the current ones.",
            ),
        ] {
            comment_on(
                manager,
                &CommentSpec {
                    target: CommentTarget::Table(PgIdent::new(table)?),
                    text,
                },
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
