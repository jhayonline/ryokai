use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, IndexOrder, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::{create_enum, id, tenant_policy, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, UniqueConstraintSpec,
        add_check_constraint, add_unique_constraint, comment_on, forward_only,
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

async fn unique_pair(
    manager: &SchemaManager<'_>,
    table: &'static str,
    name: &'static str,
    first: &'static str,
    second: &'static str,
) -> Result<(), DbErr> {
    add_unique_constraint(
        manager,
        &UniqueConstraintSpec {
            table: PgIdent::new(table)?,
            name: PgIdent::new(name)?,
            columns: vec![PgIdent::new(first)?, PgIdent::new(second)?],
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_enum(manager, "process_type", &["web", "worker", "scheduler"]).await?;
        create_enum(
            manager,
            "process_size",
            &["nano", "micro", "small", "medium", "large"],
        )
        .await?;
        create_enum(
            manager,
            "replica_phase",
            &["pending", "starting", "ready", "unhealthy", "stopped"],
        )
        .await?;
        unique_pair(
            manager,
            "environments",
            "environments_id_workspace_key",
            "id",
            "workspace_id",
        )
        .await?;
        unique_pair(
            manager,
            "projects",
            "projects_id_workspace_key",
            "id",
            "workspace_id",
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("artifacts"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("project_id")).uuid().not_null())
                    .col(ColumnDef::new(id("image_ref")).text().not_null())
                    .col(ColumnDef::new(id("image_digest")).text().not_null())
                    .col(ColumnDef::new(id("source_commit")).text())
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("artifacts_workspace_id_fkey")
                            .from(id("artifacts"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("artifacts_project_fk")
                            .from(id("artifacts"), id("project_id"))
                            .from_col(id("workspace_id"))
                            .to(id("projects"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "artifacts",
            "artifacts_ref_is_digest_pinned",
            "image_ref LIKE '%@sha256:%'",
        )
        .await?;
        check(
            manager,
            "artifacts",
            "artifacts_digest_shape",
            "image_digest ~ '^sha256:[0-9a-f]{64}$'",
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("artifacts_project_idx")
                    .table(id("artifacts"))
                    .col(id("project_id"))
                    .col((id("created_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        unique_pair(
            manager,
            "artifacts",
            "artifacts_id_workspace_key",
            "id",
            "workspace_id",
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("runtime_profiles"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("health_check_path"))
                            .text()
                            .not_null()
                            .default(""),
                    )
                    .col(
                        ColumnDef::new(id("sleep_eligible"))
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .col(
                        ColumnDef::new(id("idle_threshold_seconds"))
                            .integer()
                            .not_null()
                            .default(600),
                    )
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("runtime_profiles_workspace_id_fkey")
                            .from(id("runtime_profiles"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "runtime_profiles",
            "runtime_profiles_idle_positive",
            "idle_threshold_seconds > 0",
        )
        .await?;
        check(
            manager,
            "runtime_profiles",
            "runtime_profiles_probe_path",
            "health_check_path = '' OR health_check_path LIKE '/%'",
        )
        .await?;
        unique_pair(
            manager,
            "runtime_profiles",
            "runtime_profiles_id_workspace_key",
            "id",
            "workspace_id",
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("runtime_profiles")?),
                text: "Immutable. Changing a size creates a new profile and a new revision, which is why resizing needs no rebuild.",
            },
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("process_specs"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("runtime_profile_id")).uuid().not_null())
                    .col(
                        ColumnDef::new(id("process_type"))
                            .custom(id("process_type"))
                            .not_null(),
                    )
                    .col(ColumnDef::new(id("command")).text().not_null().default(""))
                    .col(
                        ColumnDef::new(id("size"))
                            .custom(id("process_size"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("replica_floor"))
                            .integer()
                            .not_null()
                            .default(1),
                    )
                    .col(
                        ColumnDef::new(id("replica_ceiling"))
                            .integer()
                            .not_null()
                            .default(1),
                    )
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("process_specs_workspace_id_fkey")
                            .from(id("process_specs"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("process_specs_profile_fk")
                            .from(id("process_specs"), id("runtime_profile_id"))
                            .from_col(id("workspace_id"))
                            .to(id("runtime_profiles"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .index(
                        Index::create()
                            .name("process_specs_profile_type_key")
                            .col(id("runtime_profile_id"))
                            .col(id("process_type"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            ("process_specs_floor_not_negative", "replica_floor >= 0"),
            (
                "process_specs_ceiling_above_floor",
                "replica_ceiling >= replica_floor",
            ),
            ("process_specs_ceiling_positive", "replica_ceiling >= 1"),
        ] {
            check(manager, "process_specs", name, expression).await?;
        }
        manager
            .create_index(
                Index::create()
                    .name("process_specs_profile_idx")
                    .table(id("process_specs"))
                    .col(id("runtime_profile_id"))
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("process_specs")?,
                    column: PgIdent::new("replica_floor")?,
                },
                text: "Zero means the process may sleep, which is only valid for a web process on a sleep-eligible profile.",
            },
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("secret_bundles"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(ColumnDef::new(id("version")).integer().not_null())
                    .col(ColumnDef::new(id("encrypted_values")).binary().not_null())
                    .col(
                        ColumnDef::new(id("key_count"))
                            .integer()
                            .not_null()
                            .default(0),
                    )
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("secret_bundles_workspace_id_fkey")
                            .from(id("secret_bundles"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("secret_bundles_environment_fk")
                            .from(id("secret_bundles"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .index(
                        Index::create()
                            .name("secret_bundles_environment_version_key")
                            .col(id("environment_id"))
                            .col(id("version"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        for (name, expression) in [
            ("secret_bundles_version_positive", "version >= 1"),
            ("secret_bundles_key_count_not_negative", "key_count >= 0"),
            (
                "secret_bundles_ciphertext_long_enough",
                "octet_length(encrypted_values) >= 28",
            ),
        ] {
            check(manager, "secret_bundles", name, expression).await?;
        }
        unique_pair(
            manager,
            "secret_bundles",
            "secret_bundles_id_workspace_key",
            "id",
            "workspace_id",
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("revisions"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(ColumnDef::new(id("artifact_id")).uuid().not_null())
                    .col(ColumnDef::new(id("runtime_profile_id")).uuid().not_null())
                    .col(ColumnDef::new(id("secret_bundle_id")).uuid())
                    .col(ColumnDef::new(id("version")).integer().not_null())
                    .col(timestamp("created_at"))
                    .foreign_key(
                        ForeignKey::create()
                            .name("revisions_workspace_id_fkey")
                            .from(id("revisions"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("revisions_environment_fk")
                            .from(id("revisions"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("revisions_artifact_fk")
                            .from(id("revisions"), id("artifact_id"))
                            .from_col(id("workspace_id"))
                            .to(id("artifacts"), id("id"))
                            .to_col(id("workspace_id")),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("revisions_profile_fk")
                            .from(id("revisions"), id("runtime_profile_id"))
                            .from_col(id("workspace_id"))
                            .to(id("runtime_profiles"), id("id"))
                            .to_col(id("workspace_id")),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("revisions_secret_bundle_fk")
                            .from(id("revisions"), id("secret_bundle_id"))
                            .from_col(id("workspace_id"))
                            .to(id("secret_bundles"), id("id"))
                            .to_col(id("workspace_id")),
                    )
                    .index(
                        Index::create()
                            .name("revisions_environment_version_key")
                            .col(id("environment_id"))
                            .col(id("version"))
                            .unique(),
                    )
                    .to_owned(),
            )
            .await?;
        check(
            manager,
            "revisions",
            "revisions_version_positive",
            "version >= 1",
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("revisions_environment_idx")
                    .table(id("revisions"))
                    .col(id("environment_id"))
                    .col((id("version"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        unique_pair(
            manager,
            "revisions",
            "revisions_id_workspace_key",
            "id",
            "workspace_id",
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("revisions")?),
                text: "Immutable and append-only. A rollback activates an earlier row; it never edits one.",
            },
        )
        .await?;

        manager
            .alter_table(
                Table::alter()
                    .table(id("environments"))
                    .add_column(ColumnDef::new(id("active_revision_id")).uuid())
                    .to_owned(),
            )
            .await?;
        let active_revision_fk = TableForeignKey::new()
            .name("environments_active_revision_fk")
            .from_tbl(id("environments"))
            .from_col(id("active_revision_id"))
            .from_col(id("workspace_id"))
            .to_tbl(id("revisions"))
            .to_col(id("id"))
            .to_col(id("workspace_id"))
            .to_owned();
        manager
            .alter_table(
                Table::alter()
                    .table(id("environments"))
                    .add_foreign_key(&active_revision_fk)
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("environments")?,
                    column: PgIdent::new("active_revision_id")?,
                },
                text: "The revision meant to be serving. Null before the first deploy. The controller makes the cluster match it.",
            },
        )
        .await?;

        manager
            .create_table(
                Table::create()
                    .table(id("replicas"))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("workspace_id")).uuid().not_null())
                    .col(ColumnDef::new(id("environment_id")).uuid().not_null())
                    .col(ColumnDef::new(id("revision_id")).uuid().not_null())
                    .col(ColumnDef::new(id("pod_uid")).text().not_null().unique_key())
                    .col(ColumnDef::new(id("namespace")).text().not_null())
                    .col(ColumnDef::new(id("pod_name")).text().not_null())
                    .col(
                        ColumnDef::new(id("process_type"))
                            .custom(id("process_type"))
                            .not_null(),
                    )
                    .col(
                        ColumnDef::new(id("phase"))
                            .custom(id("replica_phase"))
                            .not_null()
                            .default("pending"),
                    )
                    .col(ColumnDef::new(id("node_name")).text())
                    .col(timestamp("started_at"))
                    .col(timestamp("last_seen_at"))
                    .col(ColumnDef::new(id("stopped_at")).timestamp_with_time_zone())
                    .foreign_key(
                        ForeignKey::create()
                            .name("replicas_workspace_id_fkey")
                            .from(id("replicas"), id("workspace_id"))
                            .to(id("workspaces"), id("id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("replicas_environment_fk")
                            .from(id("replicas"), id("environment_id"))
                            .from_col(id("workspace_id"))
                            .to(id("environments"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .name("replicas_revision_fk")
                            .from(id("replicas"), id("revision_id"))
                            .from_col(id("workspace_id"))
                            .to(id("revisions"), id("id"))
                            .to_col(id("workspace_id"))
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("replicas_environment_idx")
                    .table(id("replicas"))
                    .col(id("environment_id"))
                    .col((id("started_at"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        manager
            .create_index(
                Index::create()
                    .name("replicas_live_idx")
                    .table(id("replicas"))
                    .col(id("environment_id"))
                    .and_where(Expr::col(id("stopped_at")).is_null())
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("replicas")?),
                text: "Observed state. The controller writes Deployments and reads pods back; nothing here is an instruction.",
            },
        )
        .await?;
        for (table, policy) in [
            ("artifacts", "artifacts_in_scope"),
            ("runtime_profiles", "runtime_profiles_in_scope"),
            ("process_specs", "process_specs_in_scope"),
            ("secret_bundles", "secret_bundles_in_scope"),
            ("revisions", "revisions_in_scope"),
            ("replicas", "replicas_in_scope"),
        ] {
            tenant_policy(manager, table, policy).await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
