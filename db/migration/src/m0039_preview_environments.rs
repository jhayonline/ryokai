use sea_orm_migration::{
    prelude::*,
    sea_orm::sea_query::{ConditionalStatement, Expr, Index, Table},
};

use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege,
        add_check_constraint, comment_on, forward_only, grant_columns, grant_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .alter_table(
                Table::alter()
                    .table(id("git_events"))
                    .add_column(ColumnDef::new(id("pull_request_number")).integer())
                    .add_column(ColumnDef::new(id("action")).text().not_null().default(""))
                    .add_column(
                        ColumnDef::new(id("from_fork"))
                            .boolean()
                            .not_null()
                            .default(false),
                    )
                    .to_owned(),
            )
            .await?;
        manager
            .alter_table(
                Table::alter()
                    .table(id("environments"))
                    .add_column(ColumnDef::new(id("source_pull_request")).integer())
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("environments")?,
                    column: PgIdent::new("source_pull_request")?,
                },
                text: "The pull request this preview belongs to. Null for every other kind of environment. Teardown finds the environment by it, weeks later, from nothing but a webhook.",
            },
        )
        .await?;
        manager
            .create_index(
                Index::create()
                    .name("environments_one_preview_per_pull_request")
                    .table(id("environments"))
                    .col(id("project_id"))
                    .col(id("source_pull_request"))
                    .unique()
                    .and_where(Expr::col(id("kind")).eq("preview"))
                    .and_where(Expr::col(id("deleted_at")).is_null())
                    .to_owned(),
            )
            .await?;
        add_check_constraint(
            manager,
            &CheckConstraintSpec {
                table: PgIdent::new("environments")?,
                name: PgIdent::new("environments_pull_request_is_a_preview")?,
                expression: "source_pull_request IS NULL OR kind = 'preview'",
            },
        )
        .await?;
        let forge = PgIdent::new("ryokai_forge")?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Insert],
                tables: vec![PgIdent::new("environments")?],
                roles: vec![forge.clone()],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("environments")?,
                columns: ["deleted_at", "updated_at"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![forge.clone()],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Select,
                table: PgIdent::new("git_events")?,
                columns: ["pull_request_number", "action", "from_fork"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![forge],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
