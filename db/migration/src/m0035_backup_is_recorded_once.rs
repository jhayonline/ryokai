use sea_orm_migration::{prelude::*, sea_orm::sea_query::Index};

use crate::{
    identifiers::PgIdent,
    migration_support::id,
    postgres::{CommentSpec, CommentTarget, comment_on, forward_only},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_index(
                Index::create()
                    .name("datastore_backups_once_per_datastore")
                    .table(id("datastore_backups"))
                    .col(id("datastore_id"))
                    .col(id("object_key"))
                    .unique()
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Index(PgIdent::new(
                    "datastore_backups_once_per_datastore",
                )?),
                text: "A backup is recorded once per datastore. The steward re-walks the operator's backups every pass and relies on this rather than on remembering what it has seen.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
