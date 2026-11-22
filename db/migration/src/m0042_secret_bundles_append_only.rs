use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    postgres::{
        CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on, forward_only, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // A revision names the exact version of the variables it shipped with, so a
        // rollback restores the configuration along with the code. That only holds if
        // a version, once written, never changes: the web tier may add the next
        // version and read old ones, and nothing more.
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Update, Privilege::Delete],
                tables: vec![PgIdent::new("secret_bundles")?],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        comment_on(
            manager,
            &CommentSpec {
                target: CommentTarget::Table(PgIdent::new("secret_bundles")?),
                text: "An environment's variables, one encrypted set per version (AES-256-GCM, nonce || ciphertext || tag, over a JSON object of strings). Append-only for the web tier: a change writes the next version, and a revision keeps pointing at the one it shipped with.",
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
