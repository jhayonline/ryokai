use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{
        CheckConstraintSpec, ColumnGrantSpec, CommentSpec, CommentTarget, Privilege,
        add_check_constraint, comment_on, forward_only, grant_columns,
    },
};
use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};
#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        m.alter_table(
            Table::alter()
                .table(id("process_specs"))
                .add_column(
                    ColumnDef::new(id("reserved"))
                        .boolean()
                        .not_null()
                        .default(false),
                )
                .to_owned(),
        )
        .await?;
        comment_on(m,&CommentSpec{target:CommentTarget::Column{table:PgIdent::new("process_specs")?,column:PgIdent::new("reserved")?},text:"Whether the customer bought an always-warm floor for this process. Billed as reserved_capacity rather than process_compute at the same per-shape rate: the same money, named so the bill can answer what the warmth cost."}).await?;
        add_check_constraint(
            m,
            &CheckConstraintSpec {
                table: PgIdent::new("process_specs")?,
                name: PgIdent::new("process_specs_reserved_is_warm")?,
                expression: "NOT reserved OR replica_floor > 0",
            },
        )
        .await?;
        grant_columns(
            m,
            &ColumnGrantSpec {
                privilege: Privilege::Select,
                table: PgIdent::new("process_specs")?,
                columns: vec![PgIdent::new("reserved")?],
                roles: vec![
                    PgIdent::new("ryokai_warden")?,
                    PgIdent::new("ryokai_meter")?,
                ],
            },
        )
        .await
    }
    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
