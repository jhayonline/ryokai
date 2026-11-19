use crate::{
    identifiers::PgIdent,
    migration_support::{default_table_select, worker_role},
    postgres::{
        ColumnGrantSpec, CommentSpec, CommentTarget, GrantSpec, Privilege, comment_on,
        forward_only, grant_columns, grant_table,
    },
};
use sea_orm_migration::prelude::*;
#[derive(DeriveMigrationName)]
pub struct Migration;
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        let r = worker_role(m, "ryokai_warden").await?;
        grant_table(
            m,
            &GrantSpec {
                privileges: vec![Privilege::Select],
                tables: [
                    "workspaces",
                    "projects",
                    "environments",
                    "revisions",
                    "runtime_profiles",
                    "process_specs",
                    "replicas",
                    "deployments",
                ]
                .into_iter()
                .map(PgIdent::new)
                .collect::<Result<_, _>>()?,
                roles: vec![r.clone()],
            },
        )
        .await?;
        grant_table(
            m,
            &GrantSpec {
                privileges: vec![Privilege::Select, Privilege::Insert, Privilege::Update],
                tables: vec![PgIdent::new("sleep_windows")?],
                roles: vec![r.clone()],
            },
        )
        .await?;
        grant_columns(
            m,
            &ColumnGrantSpec {
                privilege: Privilege::Update,
                table: PgIdent::new("environments")?,
                columns: ["status", "updated_at"]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                roles: vec![r.clone()],
            },
        )
        .await?;
        default_table_select(m, r.clone()).await?;
        comment_on(m,&CommentSpec{target:CommentTarget::Role(r),text:"Records sleeps and measures wakes. Moves an environment between running and sleeping; cannot touch money, secrets or revisions."}).await
    }
    async fn down(&self, _: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
