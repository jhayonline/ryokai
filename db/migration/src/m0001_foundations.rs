use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    postgres::{
        CommentSpec, CommentTarget, DefaultPrivilegeObject, DefaultPrivilegeSpec, FunctionLanguage,
        FunctionSpec, FunctionVolatility, Privilege, RoleSpec, alter_default_privileges,
        comment_on, create_function, ensure_role, forward_only, grant_database_connect,
        grant_schema_usage,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let application_role = PgIdent::new("ryokai_app")?;
        ensure_role(
            manager,
            &RoleSpec {
                name: application_role.clone(),
                superuser: false,
                bypass_rls: false,
                createdb: false,
                createrole: false,
                inherit: false,
                login: true,
            },
        )
        .await?;
        grant_database_connect(manager, &application_role).await?;
        grant_schema_usage(manager, &PgIdent::new("public")?, &application_role).await?;
        alter_default_privileges(
            manager,
            &DefaultPrivilegeSpec {
                schema: PgIdent::new("public")?,
                privileges: vec![
                    Privilege::Select,
                    Privilege::Insert,
                    Privilege::Update,
                    Privilege::Delete,
                ],
                object: DefaultPrivilegeObject::Tables,
                roles: vec![application_role.clone()],
            },
        )
        .await?;
        alter_default_privileges(
            manager,
            &DefaultPrivilegeSpec {
                schema: PgIdent::new("public")?,
                privileges: vec![Privilege::Usage, Privilege::Select],
                object: DefaultPrivilegeObject::Sequences,
                roles: vec![application_role],
            },
        )
        .await?;

        create_function(
            manager,
            &FunctionSpec {
                name: PgIdent::new("set_updated_at")?,
                arguments: "",
                returns: "trigger",
                language: FunctionLanguage::PlPgSql,
                volatility: FunctionVolatility::Volatile,
                security_definer: false,
                body: "BEGIN\n    NEW.updated_at := now();\n    RETURN NEW;\nEND",
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Function {
                    name: PgIdent::new("set_updated_at")?,
                    arguments: "",
                },
                text: "BEFORE UPDATE trigger: stamps updated_at. Attached by every table that has one.",
            },
        )
        .await?;

        create_function(
            manager,
            &FunctionSpec {
                name: PgIdent::new("current_workspace_id")?,
                arguments: "",
                returns: "uuid",
                language: FunctionLanguage::Sql,
                volatility: FunctionVolatility::Stable,
                security_definer: false,
                body: "SELECT nullif(current_setting('ryokai.workspace_id', true), '')::uuid",
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Function {
                    name: PgIdent::new("current_workspace_id")?,
                    arguments: "",
                },
                text: "Workspace scope for row-level security. NULL when unset, so policies fail closed.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
