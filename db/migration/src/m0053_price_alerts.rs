use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::{id, timestamp, uuid_primary_key},
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, PolicyCommand, PolicySpec,
        Privilege, UniqueConstraintSpec, add_check_constraint, add_unique_constraint, comment_on,
        create_policy, enable_rls, forward_only, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

const TABLE: &str = "price_alerts";

/// People who asked to be told when a price changes. They have no account, so nothing
/// the web tier or a worker runs may read them back.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = PgIdent::new(TABLE)?;
        manager
            .create_table(
                Table::create()
                    .table(id(TABLE))
                    .col(uuid_primary_key())
                    .col(ColumnDef::new(id("email")).text().not_null())
                    .col(ColumnDef::new(id("name")).text().not_null().default(""))
                    .col(timestamp("created_at"))
                    .to_owned(),
            )
            .await?;
        add_unique_constraint(
            manager,
            &UniqueConstraintSpec {
                table: table.clone(),
                name: PgIdent::new("price_alerts_email_once")?,
                columns: vec![PgIdent::new("email")?],
            },
        )
        .await?;
        for (name, expression) in [
            (
                "price_alerts_email_shape",
                "email = lower(email) AND length(email) <= 254 AND email ~ '^[^@[:space:]]+@[^@[:space:]]+[.][^@[:space:]]+$'",
            ),
            ("price_alerts_name_length", "length(name) <= 100"),
        ] {
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: table.clone(),
                    name: PgIdent::new(name)?,
                    expression,
                },
            )
            .await?;
        }

        enable_rls(manager, &table).await?;
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("price_alerts_add_only")?,
                table: table.clone(),
                command: PolicyCommand::Insert,
                roles: vec![PgIdent::new("ryokai_app")?],
                using_expression: None,
                check_expression: Some("true"),
            },
        )
        .await?;
        // A new table can be read by every worker, which bypass row-level security, and
        // read and changed by the web tier, unless it is taken back.
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Update, Privilege::Delete],
                tables: vec![table.clone()],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: vec![table.clone()],
                roles: [
                    "ryokai_conductor",
                    "ryokai_forge",
                    "ryokai_lens",
                    "ryokai_meter",
                    "ryokai_postman",
                    "ryokai_relay",
                    "ryokai_releaser",
                    "ryokai_steward",
                    "ryokai_treasury",
                    "ryokai_warden",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(table),
                text: "People to tell when a price changes. The web tier can only add to it, and no worker can read it: only the owner role can read or remove a row.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
