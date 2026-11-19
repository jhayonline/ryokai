use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    postgres::{
        CommentSpec, CommentTarget, FunctionLanguage, FunctionSpec, FunctionVolatility,
        PolicyCommand, PolicySpec, comment_on, create_function, create_policy, enable_rls,
        forward_only,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

async fn scoped_policy(
    manager: &SchemaManager<'_>,
    table: &'static str,
    policy: &'static str,
    column: &'static str,
) -> Result<(), DbErr> {
    enable_rls(manager, &PgIdent::new(table)?).await?;
    let expression = match column {
        "id" => "id = current_workspace_id()",
        "workspace_id" => "workspace_id = current_workspace_id()",
        _ => unreachable!(),
    };
    create_policy(
        manager,
        &PolicySpec {
            name: PgIdent::new(policy)?,
            table: PgIdent::new(table)?,
            command: PolicyCommand::All,
            roles: Vec::new(),
            using_expression: Some(expression),
            check_expression: Some(expression),
        },
    )
    .await
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_function(
            manager,
            &FunctionSpec {
                name: PgIdent::new("current_user_id")?,
                arguments: "",
                returns: "uuid",
                language: FunctionLanguage::Sql,
                volatility: FunctionVolatility::Stable,
                security_definer: false,
                body: "SELECT nullif(current_setting('ryokai.user_id', true), '')::uuid",
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Function {
                    name: PgIdent::new("current_user_id")?,
                    arguments: "",
                },
                text: "Authenticated user for row-level security. NULL when unset, so policies fail closed.",
            },
        )
        .await?;

        scoped_policy(manager, "workspaces", "workspaces_in_scope", "id").await?;
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("workspaces_own_membership")?,
                table: PgIdent::new("workspaces")?,
                command: PolicyCommand::Select,
                roles: Vec::new(),
                using_expression: Some(
                    "EXISTS (SELECT 1 FROM members m WHERE m.workspace_id = workspaces.id AND m.user_id = current_user_id())",
                ),
                check_expression: None,
            },
        )
        .await?;
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("workspaces_create_when_unscoped")?,
                table: PgIdent::new("workspaces")?,
                command: PolicyCommand::Insert,
                roles: Vec::new(),
                using_expression: None,
                check_expression: Some(
                    "current_workspace_id() IS NULL AND current_user_id() IS NOT NULL",
                ),
            },
        )
        .await?;

        scoped_policy(manager, "members", "members_in_scope", "workspace_id").await?;
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("members_own")?,
                table: PgIdent::new("members")?,
                command: PolicyCommand::Select,
                roles: Vec::new(),
                using_expression: Some("user_id = current_user_id()"),
                check_expression: None,
            },
        )
        .await?;

        for (table, policy) in [
            ("wallets", "wallets_in_scope"),
            ("projects", "projects_in_scope"),
            ("git_sources", "git_sources_in_scope"),
            ("environments", "environments_in_scope"),
            ("audit_log_entries", "audit_log_entries_in_scope"),
        ] {
            scoped_policy(manager, table, policy, "workspace_id").await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
