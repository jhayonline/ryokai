use sea_orm::entity::prelude::*;

use super::enums::{EnvironmentKind, EnvironmentStatus, SleepBlocker};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "environments")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub project_id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    pub kind: EnvironmentKind,
    pub status: EnvironmentStatus,
    pub branch: String,
    pub root_directory: String,
    pub region: String,
    pub hostname: String,
    pub sleep_blocker: SleepBlocker,
    pub active_revision_id: Option<Uuid>,
    pub restart_requested_at: Option<DateTimeWithTimeZone>,
    pub checking_deployment_id: Option<Uuid>,
    pub release_check_path: String,
    /// The pull request a preview environment belongs to. `None` for production.
    pub source_pull_request: Option<i32>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
    pub deleted_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
