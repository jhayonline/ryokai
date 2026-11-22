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
                    .name("deployments_workspace_recent_idx")
                    .table(id("deployments"))
                    .col(id("workspace_id"))
                    .col((id("queued_at"), IndexOrder::Desc))
                    .col((id("id"), IndexOrder::Desc))
                    .to_owned(),
            )
            .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Index(PgIdent::new("deployments_workspace_recent_idx")?),
                text: "The console's deployment list: a workspace's deployments, newest first, paged by (queued_at, id). Without it the list sorts every deployment the workspace has ever made.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
