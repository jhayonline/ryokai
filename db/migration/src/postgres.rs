use sea_orm_migration::{
    SchemaManager,
    prelude::DbErr,
    sea_orm::{ConnectionTrait, DbBackend, Statement},
};

use crate::identifiers::PgIdent;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Privilege {
    Select,
    Insert,
    Update,
    Delete,
    Usage,
}

impl Privilege {
    fn sql(self) -> &'static str {
        match self {
            Self::Select => "SELECT",
            Self::Insert => "INSERT",
            Self::Update => "UPDATE",
            Self::Delete => "DELETE",
            Self::Usage => "USAGE",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RoleSpec {
    pub name: PgIdent,
    pub superuser: bool,
    pub bypass_rls: bool,
    pub createdb: bool,
    pub createrole: bool,
    pub inherit: bool,
    pub login: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GrantSpec {
    pub privileges: Vec<Privilege>,
    pub tables: Vec<PgIdent>,
    pub roles: Vec<PgIdent>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ColumnGrantSpec {
    pub privilege: Privilege,
    pub table: PgIdent,
    pub columns: Vec<PgIdent>,
    pub roles: Vec<PgIdent>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefaultPrivilegeObject {
    Tables,
    Sequences,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefaultPrivilegeSpec {
    pub schema: PgIdent,
    pub privileges: Vec<Privilege>,
    pub object: DefaultPrivilegeObject,
    pub roles: Vec<PgIdent>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FunctionLanguage {
    Sql,
    PlPgSql,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FunctionVolatility {
    Volatile,
    Stable,
    Immutable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionSpec {
    pub name: PgIdent,
    pub arguments: &'static str,
    pub returns: &'static str,
    pub language: FunctionLanguage,
    pub volatility: FunctionVolatility,
    pub security_definer: bool,
    pub body: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerTiming {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TriggerEvent {
    Insert,
    Update,
    Delete,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerSpec {
    pub name: PgIdent,
    pub table: PgIdent,
    pub timing: TriggerTiming,
    pub event: TriggerEvent,
    pub function: PgIdent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PolicyCommand {
    All,
    Select,
    Insert,
    Update,
    Delete,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicySpec {
    pub name: PgIdent,
    pub table: PgIdent,
    pub command: PolicyCommand,
    pub roles: Vec<PgIdent>,
    pub using_expression: Option<&'static str>,
    pub check_expression: Option<&'static str>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CommentTarget {
    Table(PgIdent),
    Column {
        table: PgIdent,
        column: PgIdent,
    },
    Role(PgIdent),
    Function {
        name: PgIdent,
        arguments: &'static str,
    },
    Index(PgIdent),
    Type(PgIdent),
    Policy {
        policy: PgIdent,
        table: PgIdent,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommentSpec {
    pub target: CommentTarget,
    pub text: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckConstraintSpec {
    pub table: PgIdent,
    pub name: PgIdent,
    pub expression: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UniqueConstraintSpec {
    pub table: PgIdent,
    pub name: PgIdent,
    pub columns: Vec<PgIdent>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NullsFirstIndexSpec {
    pub name: PgIdent,
    pub table: PgIdent,
    pub column: PgIdent,
    pub predicate: Option<&'static str>,
}

pub fn forward_only(name: &str) -> DbErr {
    DbErr::Migration(format!(
        "migration {name} is forward-only; recreate the disposable database instead"
    ))
}

fn bool_attribute(
    enabled: bool,
    enabled_sql: &'static str,
    disabled_sql: &'static str,
) -> &'static str {
    if enabled { enabled_sql } else { disabled_sql }
}

fn render_role(spec: &RoleSpec) -> String {
    format!(
        "CREATE ROLE {} WITH {} {} {} {} {} {}",
        spec.name.quoted(),
        bool_attribute(spec.superuser, "SUPERUSER", "NOSUPERUSER"),
        bool_attribute(spec.bypass_rls, "BYPASSRLS", "NOBYPASSRLS"),
        bool_attribute(spec.createdb, "CREATEDB", "NOCREATEDB"),
        bool_attribute(spec.createrole, "CREATEROLE", "NOCREATEROLE"),
        bool_attribute(spec.inherit, "INHERIT", "NOINHERIT"),
        bool_attribute(spec.login, "LOGIN", "NOLOGIN"),
    )
}

fn render_database_connect_grant(database: &PgIdent, role: &PgIdent) -> String {
    format!(
        "GRANT CONNECT ON DATABASE {} TO {}",
        database.quoted(),
        role.quoted()
    )
}

fn render_schema_usage_grant(schema: &PgIdent, role: &PgIdent) -> String {
    format!(
        "GRANT USAGE ON SCHEMA {} TO {}",
        schema.quoted(),
        role.quoted()
    )
}

fn comma_join<T>(values: &[T], render: impl Fn(&T) -> String) -> String {
    values.iter().map(render).collect::<Vec<_>>().join(", ")
}

fn render_grant(spec: &GrantSpec, revoke: bool) -> Result<String, DbErr> {
    require_nonempty("privileges", &spec.privileges)?;
    require_nonempty("tables", &spec.tables)?;
    require_nonempty("roles", &spec.roles)?;
    let action = if revoke { "REVOKE" } else { "GRANT" };
    let direction = if revoke { "FROM" } else { "TO" };
    Ok(format!(
        "{action} {} ON {} {direction} {}",
        comma_join(&spec.privileges, |privilege| privilege.sql().to_owned()),
        comma_join(&spec.tables, PgIdent::quoted),
        comma_join(&spec.roles, PgIdent::quoted),
    ))
}

fn render_column_grant(spec: &ColumnGrantSpec, revoke: bool) -> Result<String, DbErr> {
    require_nonempty("columns", &spec.columns)?;
    require_nonempty("roles", &spec.roles)?;
    let action = if revoke { "REVOKE" } else { "GRANT" };
    let direction = if revoke { "FROM" } else { "TO" };
    Ok(format!(
        "{action} {} ({}) ON {} {direction} {}",
        spec.privilege.sql(),
        comma_join(&spec.columns, PgIdent::quoted),
        spec.table.quoted(),
        comma_join(&spec.roles, PgIdent::quoted),
    ))
}

fn render_default_privileges(spec: &DefaultPrivilegeSpec) -> Result<String, DbErr> {
    require_nonempty("privileges", &spec.privileges)?;
    require_nonempty("roles", &spec.roles)?;
    let object = match spec.object {
        DefaultPrivilegeObject::Tables => "TABLES",
        DefaultPrivilegeObject::Sequences => "SEQUENCES",
    };
    Ok(format!(
        "ALTER DEFAULT PRIVILEGES IN SCHEMA {} GRANT {} ON {object} TO {}",
        spec.schema.quoted(),
        comma_join(&spec.privileges, |privilege| privilege.sql().to_owned()),
        comma_join(&spec.roles, PgIdent::quoted),
    ))
}

fn render_function(spec: &FunctionSpec) -> Result<String, DbErr> {
    if spec.body.contains("$ryokai$") {
        return Err(DbErr::Custom(
            "function body contains reserved $ryokai$ delimiter".to_owned(),
        ));
    }
    let language = match spec.language {
        FunctionLanguage::Sql => "sql",
        FunctionLanguage::PlPgSql => "plpgsql",
    };
    let volatility = match spec.volatility {
        FunctionVolatility::Volatile => "VOLATILE",
        FunctionVolatility::Stable => "STABLE",
        FunctionVolatility::Immutable => "IMMUTABLE",
    };
    let security = if spec.security_definer {
        " SECURITY DEFINER"
    } else {
        ""
    };
    Ok(format!(
        "CREATE FUNCTION {}({}) RETURNS {} LANGUAGE {language} {volatility}{security} AS $ryokai$\n{}\n$ryokai$",
        spec.name.quoted(),
        spec.arguments,
        spec.returns,
        spec.body,
    ))
}

fn render_trigger(spec: &TriggerSpec) -> String {
    let timing = match spec.timing {
        TriggerTiming::Before => "BEFORE",
        TriggerTiming::After => "AFTER",
    };
    let event = match spec.event {
        TriggerEvent::Insert => "INSERT",
        TriggerEvent::Update => "UPDATE",
        TriggerEvent::Delete => "DELETE",
    };
    format!(
        "CREATE TRIGGER {} {timing} {event} ON {} FOR EACH ROW EXECUTE FUNCTION {}()",
        spec.name.quoted(),
        spec.table.quoted(),
        spec.function.quoted(),
    )
}

fn render_policy(spec: &PolicySpec) -> String {
    let command = match spec.command {
        PolicyCommand::All => "ALL",
        PolicyCommand::Select => "SELECT",
        PolicyCommand::Insert => "INSERT",
        PolicyCommand::Update => "UPDATE",
        PolicyCommand::Delete => "DELETE",
    };
    let mut sql = format!(
        "CREATE POLICY {} ON {} FOR {command}",
        spec.name.quoted(),
        spec.table.quoted()
    );
    if !spec.roles.is_empty() {
        sql.push_str(" TO ");
        sql.push_str(&comma_join(&spec.roles, PgIdent::quoted));
    }
    if let Some(expression) = spec.using_expression {
        sql.push_str(" USING (");
        sql.push_str(expression);
        sql.push(')');
    }
    if let Some(expression) = spec.check_expression {
        sql.push_str(" WITH CHECK (");
        sql.push_str(expression);
        sql.push(')');
    }
    sql
}

fn render_comment(spec: &CommentSpec) -> String {
    let target = match &spec.target {
        CommentTarget::Table(table) => format!("TABLE {}", table.quoted()),
        CommentTarget::Column { table, column } => {
            format!("COLUMN {}.{}", table.quoted(), column.quoted())
        }
        CommentTarget::Role(role) => format!("ROLE {}", role.quoted()),
        CommentTarget::Function { name, arguments } => {
            format!("FUNCTION {}({arguments})", name.quoted())
        }
        CommentTarget::Index(index) => format!("INDEX {}", index.quoted()),
        CommentTarget::Type(type_name) => format!("TYPE {}", type_name.quoted()),
        CommentTarget::Policy { policy, table } => {
            format!("POLICY {} ON {}", policy.quoted(), table.quoted())
        }
    };
    format!("COMMENT ON {target} IS '{}'", spec.text.replace('\'', "''"))
}

fn render_check_constraint(spec: &CheckConstraintSpec) -> String {
    format!(
        "ALTER TABLE {} ADD CONSTRAINT {} CHECK ({})",
        spec.table.quoted(),
        spec.name.quoted(),
        spec.expression
    )
}

fn render_unique_constraint(spec: &UniqueConstraintSpec) -> Result<String, DbErr> {
    require_nonempty("columns", &spec.columns)?;
    Ok(format!(
        "ALTER TABLE {} ADD CONSTRAINT {} UNIQUE ({})",
        spec.table.quoted(),
        spec.name.quoted(),
        comma_join(&spec.columns, PgIdent::quoted)
    ))
}

fn render_nulls_first_index(spec: &NullsFirstIndexSpec) -> String {
    let mut sql = format!(
        "CREATE INDEX {} ON {} ({} NULLS FIRST)",
        spec.name.quoted(),
        spec.table.quoted(),
        spec.column.quoted(),
    );
    if let Some(predicate) = spec.predicate {
        sql.push_str(" WHERE ");
        sql.push_str(predicate);
    }
    sql
}

fn require_nonempty<T>(name: &str, values: &[T]) -> Result<(), DbErr> {
    if values.is_empty() {
        Err(DbErr::Custom(format!("{name} must not be empty")))
    } else {
        Ok(())
    }
}

fn ensure_postgres(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    if manager.get_database_backend() == DbBackend::Postgres {
        Ok(())
    } else {
        Err(DbErr::Custom(
            "Ryokai migrations require PostgreSQL".to_owned(),
        ))
    }
}

async fn execute_unprepared(manager: &SchemaManager<'_>, sql: String) -> Result<(), DbErr> {
    ensure_postgres(manager)?;
    manager.get_connection().execute_unprepared(&sql).await?;
    Ok(())
}

pub async fn ensure_role(manager: &SchemaManager<'_>, spec: &RoleSpec) -> Result<(), DbErr> {
    ensure_postgres(manager)?;
    let statement = Statement::from_sql_and_values(
        DbBackend::Postgres,
        "SELECT rolsuper, rolbypassrls, rolcreatedb, rolcreaterole, rolinherit, rolcanlogin FROM pg_roles WHERE rolname = $1",
        [spec.name.as_str().into()],
    );
    let observed = manager.get_connection().query_one_raw(statement).await?;

    let Some(observed) = observed else {
        return execute_unprepared(manager, render_role(spec)).await;
    };

    let actual = RoleSpec {
        name: spec.name.clone(),
        superuser: observed.try_get("", "rolsuper")?,
        bypass_rls: observed.try_get("", "rolbypassrls")?,
        createdb: observed.try_get("", "rolcreatedb")?,
        createrole: observed.try_get("", "rolcreaterole")?,
        inherit: observed.try_get("", "rolinherit")?,
        login: observed.try_get("", "rolcanlogin")?,
    };
    if actual == *spec {
        Ok(())
    } else {
        Err(DbErr::Custom(format!(
            "role {} has unexpected security attributes: expected {spec:?}, observed {actual:?}",
            spec.name.quoted()
        )))
    }
}

pub async fn grant_database_connect(
    manager: &SchemaManager<'_>,
    role: &PgIdent,
) -> Result<(), DbErr> {
    ensure_postgres(manager)?;
    let result = manager
        .get_connection()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT current_database() AS database_name".to_owned(),
        ))
        .await?
        .ok_or_else(|| DbErr::Custom("current_database() returned no row".to_owned()))?;
    let database_name: String = result.try_get("", "database_name")?;
    let database = PgIdent::from_database_name(&database_name)?;
    execute_unprepared(manager, render_database_connect_grant(&database, role)).await
}

pub async fn grant_schema_usage(
    manager: &SchemaManager<'_>,
    schema: &PgIdent,
    role: &PgIdent,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_schema_usage_grant(schema, role)).await
}

pub async fn grant_table(manager: &SchemaManager<'_>, spec: &GrantSpec) -> Result<(), DbErr> {
    execute_unprepared(manager, render_grant(spec, false)?).await
}

pub async fn revoke_table(manager: &SchemaManager<'_>, spec: &GrantSpec) -> Result<(), DbErr> {
    execute_unprepared(manager, render_grant(spec, true)?).await
}

pub async fn grant_columns(
    manager: &SchemaManager<'_>,
    spec: &ColumnGrantSpec,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_column_grant(spec, false)?).await
}

pub async fn revoke_columns(
    manager: &SchemaManager<'_>,
    spec: &ColumnGrantSpec,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_column_grant(spec, true)?).await
}

pub async fn alter_default_privileges(
    manager: &SchemaManager<'_>,
    spec: &DefaultPrivilegeSpec,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_default_privileges(spec)?).await
}

pub async fn create_function(
    manager: &SchemaManager<'_>,
    spec: &FunctionSpec,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_function(spec)?).await
}

pub async fn create_trigger(manager: &SchemaManager<'_>, spec: &TriggerSpec) -> Result<(), DbErr> {
    execute_unprepared(manager, render_trigger(spec)).await
}

pub async fn enable_rls(manager: &SchemaManager<'_>, table: &PgIdent) -> Result<(), DbErr> {
    execute_unprepared(
        manager,
        format!("ALTER TABLE {} ENABLE ROW LEVEL SECURITY", table.quoted()),
    )
    .await
}

pub async fn drop_policy(
    manager: &SchemaManager<'_>,
    policy: &PgIdent,
    table: &PgIdent,
) -> Result<(), DbErr> {
    execute_unprepared(
        manager,
        format!("DROP POLICY {} ON {}", policy.quoted(), table.quoted()),
    )
    .await
}

pub async fn create_policy(manager: &SchemaManager<'_>, spec: &PolicySpec) -> Result<(), DbErr> {
    execute_unprepared(manager, render_policy(spec)).await
}

pub async fn comment_on(manager: &SchemaManager<'_>, spec: &CommentSpec) -> Result<(), DbErr> {
    execute_unprepared(manager, render_comment(spec)).await
}

pub async fn add_check_constraint(
    manager: &SchemaManager<'_>,
    spec: &CheckConstraintSpec,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_check_constraint(spec)).await
}

pub async fn add_unique_constraint(
    manager: &SchemaManager<'_>,
    spec: &UniqueConstraintSpec,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_unique_constraint(spec)?).await
}

pub async fn create_nulls_first_index(
    manager: &SchemaManager<'_>,
    spec: &NullsFirstIndexSpec,
) -> Result<(), DbErr> {
    execute_unprepared(manager, render_nulls_first_index(spec)).await
}

#[cfg(test)]
mod tests {
    use super::{RoleSpec, render_database_connect_grant, render_role};
    use crate::identifiers::PgIdent;

    #[test]
    fn database_grant_quotes_the_connected_database() {
        let sql = render_database_connect_grant(
            &PgIdent::new("parity_database").unwrap(),
            &PgIdent::new("ryokai_app").unwrap(),
        );
        assert_eq!(
            sql,
            "GRANT CONNECT ON DATABASE \"parity_database\" TO \"ryokai_app\""
        );
    }

    #[test]
    fn role_spec_renders_every_security_attribute() {
        let sql = render_role(&RoleSpec {
            name: PgIdent::new("ryokai_app").unwrap(),
            superuser: false,
            bypass_rls: true,
            createdb: false,
            createrole: false,
            inherit: true,
            login: true,
        });

        for expected in [
            "NOSUPERUSER",
            "BYPASSRLS",
            "NOCREATEDB",
            "NOCREATEROLE",
            "INHERIT",
            "LOGIN",
        ] {
            assert!(sql.contains(expected), "missing {expected} in {sql}");
        }
    }

    #[test]
    fn arbitrary_sql_is_not_part_of_the_public_api() {
        let source = include_str!("postgres.rs");
        assert!(!source.lines().any(|line| {
            let line = line.trim_start();
            line.starts_with("pub fn execute_unprepared")
                || line.starts_with("pub async fn execute_unprepared")
        }));
        assert!(
            !source
                .lines()
                .any(|line| line.trim_start().starts_with("pub struct RawSql"))
        );
    }
}
