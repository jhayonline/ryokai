use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    postgres::{ColumnGrantSpec, Privilege, forward_only, grant_columns},
};

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Lets the release step record that it returned an environment to an earlier
/// revision's code with newer variables. That is a new revision, which has to be
/// watched like any other, and what it watches is a deployment.
///
/// Only what such a deployment says. It cannot claim to be a build.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Insert,
                table: PgIdent::new("deployments")?,
                columns: [
                    "workspace_id",
                    "environment_id",
                    "trigger",
                    "status",
                    "source_branch",
                    "source_message",
                    "framework",
                    "artifact_id",
                    "runtime_profile_id",
                    "revision_id",
                    "started_at",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
                roles: vec![PgIdent::new("ryokai_releaser")?],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
