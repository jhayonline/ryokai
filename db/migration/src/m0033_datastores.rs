use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, IndexOrder, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::{create_enum, id, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, PolicyCommand,
        PolicySpec, Privilege, UniqueConstraintSpec, add_check_constraint, add_unique_constraint,
        comment_on, create_policy, enable_rls, forward_only, grant_columns, revoke_table,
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

async fn scoped_policy(
    manager: &SchemaManager<'_>,
    table: &'static str,
    policy: &'static str,
    check_expression: &'static str,
) -> Result<(), DbErr> {
    enable_rls(manager, &PgIdent::new(table)?).await?;
    create_policy(
        manager,
        &PolicySpec {
            name: PgIdent::new(policy)?,
            table: PgIdent::new(table)?,
            command: PolicyCommand::All,
            roles: Vec::new(),
            using_expression: Some("workspace_id = current_workspace_id()"),
            check_expression: Some(check_expression),
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_enum(manager, "datastore_engine", &["postgres", "valkey"]).await?;
        create_enum(
            manager,
            "datastore_status",
            &[
                "requested",
                "provisioning",
                "available",
                "restoring",
                "failed",
                "deleting",
            ],
        )
        .await?;
        create_enum(
            manager,
            "backup_kind",
            &["scheduled", "manual", "pre_restore"],
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("datastores"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("engine"))
                            .custom(id("datastore_engine"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("status"))
                            .custom(id("datastore_status"))
                            .not_null()
                            .default("requested"),
                    )
                    .col(
                        ColumnDef::new(id("size"))
                            .custom(id("process_size"))
                            .not_null()
                            .default("nano"),
                    )
                    .col(ColumnDef::new(id("name")).text().not_null())
                    .col(
                        ColumnDef::new(id("cluster_name"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(
                        ColumnDef::new(id("database_name"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(
                        ColumnDef::new(id("role_name"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(
                        ColumnDef::new(id("dedicated"))
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .col(
                        ColumnDef::new(id("retention_days"))
                            .integer()
                            .not_null()
                            .default(7),
                    )
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(ColumnDef::new(id("available_at")).timestamp_with_time_zone())
                    .col(timestamp("created_at"))
                    .col(timestamp("updated_at"))
                    .col(ColumnDef::new(id("deleted_at")).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("datastores_workspace_id_fkey")
                            .from(id("datastores"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("datastores_environment_fk")
                            .from(id("datastores"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        add_unique_constraint(
            manager,
            &UniqueConstraintSpec {
                table: PgIdent::new("datastores")?,
                name: PgIdent::new("datastores_id_workspace_key")?,
                columns: ["id", "workspace_id"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
            },
        )
        .await?;
        for (name, expression) in [
            (
                "datastores_name_check",
                "name ~ '^[a-z][a-z0-9_]{0,38}[a-z0-9]$'",
            ),
            (
                "datastores_retention_days_check",
                "retention_days BETWEEN 1 AND 365",
            ),
            (
                "datastores_available_is_located",
                "status <> 'available' OR (cluster_name <> '' AND database_name <> '' AND role_name <> '')",
            ),
            (
                "datastores_available_has_a_time",
                "(status = 'available') <= (available_at IS NOT NULL)",
            ),
            (
                "datastores_failure_has_a_reason",
                "status <> 'failed' OR failure_reason IS NOT NULL",
            ),
        ] {
            check(manager, "datastores", name, expression).await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("datastores_name_per_environment")
                    .table(id("datastores"))
                    .col(id("environment_id"))
                    .col(id("name"))
                    .unique()
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("datastores_workspace_idx")
                    .table(id("datastores"))
                    .col(id("workspace_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("datastores_environment_idx")
                    .table(id("datastores"))
                    .col(id("environment_id"))
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("datastores")?), text: "A managed database or cache belonging to an environment. Its own row with its own life, because the data outlives the application in front of it." }).await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Column { table: PgIdent::new("datastores")?, column: PgIdent::new("available_at")? }, text: "First time it accepted a connection. Billing starts here rather than at request: a database nobody can reach is not one they have." }).await?;

        manager
            .create_table(
                Table::create()
                    .table(id("datastore_backups"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("datastore_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("kind"))
                            .custom(id("backup_kind"))
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("object_key")).text().not_null())
                    .col(
                        ColumnDef::new(id("size_bytes"))
                            .big_integer()
                            .not_null()
                            .default(0),
                    )
                    .col(timestamp("started_at"))
                    .col(ColumnDef::new(id("completed_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(
                        ColumnDef::new(id("expires_at"))
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("datastore_backups_workspace_id_fkey")
                            .from(id("datastore_backups"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("datastore_backups_datastore_fk")
                            .from(id("datastore_backups"), id("datastore_id"))
                            .from_col(id("workspace_id"))
                            .to(id("datastores"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "datastore_backups",
            "datastore_backups_size_bytes_check",
            "size_bytes >= 0",
        )
        .await?;
        check(
            manager,
            "datastore_backups",
            "datastore_backups_completion_follows_start",
            "completed_at IS NULL OR completed_at >= started_at",
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("datastore_backups_restorable_idx")
                    .table(id("datastore_backups"))
                    .col(id("datastore_id"))
                    .col((id("completed_at"), IndexOrder::Desc))
                    .and_where(Expr::col(id("completed_at")).is_not_null())
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("datastore_backups_expiry_idx")
                    .table(id("datastore_backups"))
                    .col(id("expires_at"))
                    .to_owned(),
            )
            .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("datastore_backups")?), text: "One recorded backup. A row here claims something restorable exists in object storage; only a restore proves it, which is why the drills are scheduled rather than intended." }).await?;

        manager
            .create_table(
                Table::create()
                    .table(id("datastore_restores"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("source_datastore_id")).uuid().not_null())
                    .col(ColumnDef::new(id("target_datastore_id")).uuid().not_null())
                    .col(ColumnDef::new(id("backup_id")).uuid())
                    .col(
                        ColumnDef::new(id("recovery_target"))
                            .timestamp_with_time_zone()
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("requested_by_user_id")).uuid())
                    .col(timestamp("started_at"))
                    .col(ColumnDef::new(id("completed_at")).timestamp_with_time_zone())
                    .col(ColumnDef::new(id("failure_reason")).text())
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("datastore_restores_workspace_id_fkey")
                            .from(id("datastore_restores"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("datastore_restores_target_fk")
                            .from(id("datastore_restores"), id("target_datastore_id"))
                            .from_col(id("workspace_id"))
                            .to(id("datastores"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("datastore_restores_requested_by_user_id_fkey")
                            .from(id("datastore_restores"), id("requested_by_user_id"))
                            .to(id("users"), id("id"))
                            .on_delete(ForeignKeyAction::SetNull),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "datastore_restores",
            "datastore_restores_lands_elsewhere",
            "target_datastore_id <> source_datastore_id",
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("datastore_restores_source_idx")
                    .table(id("datastore_restores"))
                    .col(id("source_datastore_id"))
                    .col((id("started_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        comment_on(manager, &CommentSpec { target: CommentTarget::Table(PgIdent::new("datastore_restores")?), text: "A restore, recorded in its own right. Restores are the one operation customers perform while frightened, and who restored what to when is what they ask for afterwards." }).await?;

        scoped_policy(
            manager,
            "datastores",
            "datastores_in_scope",
            "workspace_id = current_workspace_id() AND status IN ('requested', 'deleting')",
        )
        .await?;
        scoped_policy(
            manager,
            "datastore_backups",
            "datastore_backups_in_scope",
            "workspace_id = current_workspace_id()",
        )
        .await?;
        scoped_policy(
            manager,
            "datastore_restores",
            "datastore_restores_in_scope",
            "workspace_id = current_workspace_id()",
        )
        .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert, Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("datastore_backups")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Update],
                tables: vec![PgIdent::new("datastores")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("datastores")?,
                columns: [
                    "name",
                    "size",
                    "retention_days",
                    "status",
                    "deleted_at",
                    "updated_at",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
