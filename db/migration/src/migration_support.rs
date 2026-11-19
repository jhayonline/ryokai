use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{Alias, Expr, extension::postgres::Type},
};

use crate::{
    identifiers::PgIdent,
    postgres::{
        DefaultPrivilegeObject, DefaultPrivilegeSpec, PolicyCommand, PolicySpec, Privilege,
        RoleSpec, TriggerEvent, TriggerSpec, TriggerTiming, alter_default_privileges,
        create_policy, create_trigger, enable_rls, ensure_role, grant_database_connect,
        grant_schema_usage,
    },
};

pub(crate) fn id(name: &'static str) -> Alias {
    Alias::new(name)
}

pub(crate) fn uuid_primary_key() -> ColumnDef {
    let mut column = ColumnDef::new(id("id"));
    column
        .uuid()
        .not_null()
        .primary_key()
        .default(Expr::cust("gen_random_uuid()"));
    column
}

pub(crate) fn timestamp(name: &'static str) -> ColumnDef {
    let mut column = ColumnDef::new(id(name));
    column
        .timestamp_with_time_zone()
        .not_null()
        .default(Expr::cust("now()"));
    column
}

pub(crate) async fn create_enum(
    manager: &SchemaManager<'_>,
    name: &'static str,
    values: &'static [&'static str],
) -> Result<(), DbErr> {
    manager
        .create_type(
            Type::create()
                .as_enum(id(name))
                .values(values.iter().copied().map(id))
                .to_owned(),
        )
        .await
}

pub(crate) async fn update_trigger(
    manager: &SchemaManager<'_>,
    table: &'static str,
    name: &'static str,
) -> Result<(), DbErr> {
    create_trigger(
        manager,
        &TriggerSpec {
            name: PgIdent::new(name)?,
            table: PgIdent::new(table)?,
            timing: TriggerTiming::Before,
            event: TriggerEvent::Update,
            function: PgIdent::new("set_updated_at")?,
        },
    )
    .await
}

pub(crate) async fn tenant_policy(
    manager: &SchemaManager<'_>,
    table: &'static str,
    policy: &'static str,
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
            check_expression: Some("workspace_id = current_workspace_id()"),
        },
    )
    .await
}

pub(crate) async fn worker_role(
    manager: &SchemaManager<'_>,
    name: &'static str,
) -> Result<PgIdent, DbErr> {
    let role = PgIdent::new(name)?;
    ensure_role(
        manager,
        &RoleSpec {
            name: role.clone(),
            superuser: false,
            bypass_rls: true,
            createdb: false,
            createrole: false,
            inherit: false,
            login: true,
        },
    )
    .await?;
    grant_database_connect(manager, &role).await?;
    grant_schema_usage(manager, &PgIdent::new("public")?, &role).await?;
    Ok(role)
}

pub(crate) async fn default_table_select(
    manager: &SchemaManager<'_>,
    role: PgIdent,
) -> Result<(), DbErr> {
    alter_default_privileges(
        manager,
        &DefaultPrivilegeSpec {
            schema: PgIdent::new("public")?,
            privileges: vec![Privilege::Select],
            object: DefaultPrivilegeObject::Tables,
            roles: vec![role],
        },
    )
    .await
}
