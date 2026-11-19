use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    postgres::{CommentSpec, CommentTarget, comment_on, drop_policy, forward_only},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        drop_policy(
            manager,
            &PgIdent::new("workspaces_create_when_unscoped")?,
            &PgIdent::new("workspaces")?,
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Policy {
                    policy: PgIdent::new("workspaces_in_scope")?,
                    table: PgIdent::new("workspaces")?,
                },
                text: "The only write path. Workspace creation sets scope to a client-generated id first, so creating and reading back a new workspace goes through this policy like any other write.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
