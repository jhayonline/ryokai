use sea_orm_migration::prelude::*;

use crate::{
    identifiers::PgIdent,
    postgres::{
        ColumnGrantSpec, GrantSpec, PolicyCommand, PolicySpec, Privilege, create_policy,
        drop_policy, forward_only, grant_columns, revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = PgIdent::new("hostnames")?;

        // The one policy covered every command with a check that the row is still
        // unverified. That stopped the web tier marking its own claim verified, but it
        // also stopped it touching a row ever again once it was: a verified domain could
        // not be removed or made primary. Which columns may change is now the grant's
        // job, and the policy only keeps a workspace to its own rows.
        drop_policy(manager, &PgIdent::new("hostnames_in_scope")?, &table).await?;
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("hostnames_read")?,
                table: table.clone(),
                command: PolicyCommand::Select,
                roles: Vec::new(),
                using_expression: Some("workspace_id = current_workspace_id()"),
                check_expression: None,
            },
        )
        .await?;
        // A new claim starts unproved and without a certificate. Only the controller,
        // which looked up the record itself, says otherwise.
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("hostnames_claim")?,
                table: table.clone(),
                command: PolicyCommand::Insert,
                roles: Vec::new(),
                using_expression: None,
                check_expression: Some(
                    "workspace_id = current_workspace_id() AND verification = 'pending' AND certificate = 'none' AND verified_at IS NULL",
                ),
            },
        )
        .await?;
        create_policy(
            manager,
            &PolicySpec {
                name: PgIdent::new("hostnames_change")?,
                table: table.clone(),
                command: PolicyCommand::Update,
                roles: Vec::new(),
                using_expression: Some("workspace_id = current_workspace_id()"),
                check_expression: Some("workspace_id = current_workspace_id()"),
            },
        )
        .await?;

        // Removal is a soft delete, and the proof columns are the controller's.
        revoke_table(
            manager,
            &GrantSpec {
                privileges: vec![Privilege::Update, Privilege::Delete],
                tables: vec![table.clone()],
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await?;
        grant_columns(
            manager,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table,
                columns: ["primary", "deleted_at", "updated_at"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![PgIdent::new("ryokai_app")?],
            },
        )
        .await
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
