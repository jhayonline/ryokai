use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on,
        forward_only, grant_columns, grant_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let conductor = PgIdent::new("ryokai_conductor")?;
        grant_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: vec![PgIdent::new("hostnames")?],
                roles: vec![conductor.clone()],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("hostnames")?,
                columns: [
                    "verification",
                    "certificate",
                    "verified_at",
                    "last_checked_at",
                    "failure_reason",
                    "updated_at",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
                roles: vec![conductor],
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Column {
                    table: PgIdent::new("hostnames")?,
                    column: PgIdent::new("last_checked_at")?,
                },
                text: "When the controller last looked for the TXT record. Written by the controller, read by the dashboard, and shown to the customer because \"checked four minutes ago\" is the difference between waiting and wondering.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
