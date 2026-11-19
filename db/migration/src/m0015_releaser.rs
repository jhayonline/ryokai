use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, id, worker_role},
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on,
        forward_only, grant_columns, grant_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

async fn table_grant(
    manager: &SchemaManager<'_>,
    role: &PgIdent,
    privileges: Vec<Privilege>,
    tables: &'static [&'static str],
) -> Result<(), DbErr> {
    grant_table(
        manager,
        &GrantSpec {
            privileges,
            tables: tables
                .iter()
                .copied()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
            roles: vec![role.clone()],
        },
    )
    .await
}

async fn update_columns(
    manager: &SchemaManager<'_>,
    role: &PgIdent,
    table: &'static str,
    columns: &'static [&'static str],
) -> Result<(), DbErr> {
    grant_columns(
        manager,
        &ColumnGrantSpec {
            privilege: Privilege::Update,
            table: PgIdent::new(table)?,
            columns: columns
                .iter()
                .copied()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
            roles: vec![role.clone()],
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let role = worker_role(manager, "ryokai_releaser").await?;
        table_grant(
            manager,
            &role,
            vec![Privilege::Select],
            &[
                "workspaces",
                "projects",
                "environments",
                "deployments",
                "artifacts",
                "runtime_profiles",
                "process_specs",
                "secret_bundles",
                "revisions",
                "replicas",
            ],
        )
        .await?;
        table_grant(manager, &role, vec![Privilege::Insert], &["revisions"]).await?;
        update_columns(
            manager,
            &role,
            "environments",
            &["active_revision_id", "status", "updated_at"],
        )
        .await?;
        update_columns(
            manager,
            &role,
            "deployments",
            &[
                "revision_id",
                "status",
                "failure_reason",
                "finished_at",
                "updated_at",
            ],
        )
        .await?;
        table_grant(
            manager,
            &role,
            vec![Privilege::Select, Privilege::Insert],
            &["deployment_log_lines", "audit_log_entries"],
        )
        .await?;
        default_table_select(manager, role).await?;

        manager
            .alter_table(
                Table::alter()
                    .table(id("replicas"))
                    .add_column(ColumnDef::new(id("detail")).text())
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("replicas")?,
                    column: PgIdent::new("detail")?,
                },
                text: "The container waiting reason and message, as Kubernetes reported it. What a developer needs when a deploy will not go ready.",
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("replicas")?,
                columns: vec![PgIdent::new("detail")?],
                roles: vec![PgIdent::new("ryokai_conductor")?],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
