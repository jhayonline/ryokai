use sea_orm::entity::prelude::*;

use super::enums::{
    Builder, DeploymentFailureKind, DeploymentStatus, DeploymentTrigger, Framework,
};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "deployments")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub trigger: DeploymentTrigger,
    pub status: DeploymentStatus,
    pub source_branch: String,
    pub source_commit: String,
    pub source_message: String,
    pub builder: Builder,
    pub framework: Framework,
    pub root_directory: String,
    pub artifact_id: Option<Uuid>,
    pub runtime_profile_id: Option<Uuid>,
    pub revision_id: Option<Uuid>,
    pub job_name: Option<String>,
    pub failure_reason: Option<String>,
    pub queued_at: DateTimeWithTimeZone,
    pub started_at: Option<DateTimeWithTimeZone>,
    pub finished_at: Option<DateTimeWithTimeZone>,
    pub build_started_at: Option<DateTimeWithTimeZone>,
    pub build_finished_at: Option<DateTimeWithTimeZone>,
    pub takeovers: i32,
    pub switched_at: Option<DateTimeWithTimeZone>,
    pub previous_revision_id: Option<Uuid>,
    pub previous_tested_at: Option<DateTimeWithTimeZone>,
    pub breaks_previous: bool,
    pub released_anyway_by_user_id: Option<Uuid>,
    pub failure_kind: Option<DeploymentFailureKind>,
    pub automatic: bool,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
