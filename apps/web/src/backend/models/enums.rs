//! PostgreSQL enum types used by the entities.

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

/// A member's authority within a workspace.
///
/// Variants are declared least to most privileged, matching the order of the
/// PostgreSQL `member_role` type, so the derived `Ord` agrees with `role >= 'x'` in SQL.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    Serialize,
    Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "member_role")]
#[serde(rename_all = "snake_case")]
pub enum MemberRole {
    #[sea_orm(string_value = "observer")]
    Observer,
    #[sea_orm(string_value = "engineer")]
    Engineer,
    #[sea_orm(string_value = "maintainer")]
    Maintainer,
    #[sea_orm(string_value = "owner")]
    Owner,
}

impl MemberRole {
    pub const ALL: [Self; 4] = [
        Self::Observer,
        Self::Engineer,
        Self::Maintainer,
        Self::Owner,
    ];

    /// The PostgreSQL label, which is also what the API and the pages show.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Observer => "observer",
            Self::Engineer => "engineer",
            Self::Maintainer => "maintainer",
            Self::Owner => "owner",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.as_str() == value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "workspace_status")]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceStatus {
    #[sea_orm(string_value = "active")]
    Active,
    #[sea_orm(string_value = "suspended")]
    Suspended,
    #[sea_orm(string_value = "closed")]
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(
    rs_type = "String",
    db_type = "Enum",
    enum_name = "session_revocation_reason"
)]
#[serde(rename_all = "snake_case")]
pub enum SessionRevocationReason {
    #[sea_orm(string_value = "signed_out")]
    SignedOut,
    #[sea_orm(string_value = "password_changed")]
    PasswordChanged,
    #[sea_orm(string_value = "membership_removed")]
    MembershipRemoved,
    #[sea_orm(string_value = "refresh_token_reuse")]
    RefreshTokenReuse,
    #[sea_orm(string_value = "administrative")]
    Administrative,
}

// --- the build path -------------------------------------------------------

/// Where a project's code is hosted.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "git_provider")]
#[serde(rename_all = "snake_case")]
pub enum GitProvider {
    #[sea_orm(string_value = "github")]
    Github,
}

impl GitProvider {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
        }
    }
}

/// Whether an environment is a project's production one or a preview.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "environment_kind")]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentKind {
    #[sea_orm(string_value = "production")]
    Production,
    #[sea_orm(string_value = "preview")]
    Preview,
}

impl EnvironmentKind {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::Preview => "preview",
        }
    }
}

/// Where an environment is in its life.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "environment_status")]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentStatus {
    #[sea_orm(string_value = "created")]
    Created,
    #[sea_orm(string_value = "deploying")]
    Deploying,
    #[sea_orm(string_value = "running")]
    Running,
    #[sea_orm(string_value = "sleeping")]
    Sleeping,
    #[sea_orm(string_value = "suspended")]
    Suspended,
    #[sea_orm(string_value = "failed")]
    Failed,
    #[sea_orm(string_value = "archived")]
    Archived,
}

impl EnvironmentStatus {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Deploying => "deploying",
            Self::Running => "running",
            Self::Sleeping => "sleeping",
            Self::Suspended => "suspended",
            Self::Failed => "failed",
            Self::Archived => "archived",
        }
    }
}

/// What started a deployment.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "deployment_trigger")]
#[serde(rename_all = "snake_case")]
pub enum DeploymentTrigger {
    #[sea_orm(string_value = "push")]
    Push,
    #[sea_orm(string_value = "manual")]
    Manual,
    #[sea_orm(string_value = "rollback")]
    Rollback,
    #[sea_orm(string_value = "api")]
    Api,
}

impl DeploymentTrigger {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Push => "push",
            Self::Manual => "manual",
            Self::Rollback => "rollback",
            Self::Api => "api",
        }
    }
}

/// What a deployment failed at.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "Enum",
    enum_name = "deployment_failure_kind"
)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentFailureKind {
    #[sea_orm(string_value = "detecting")]
    Detecting,
    #[sea_orm(string_value = "building")]
    Building,
    #[sea_orm(string_value = "publishing")]
    Publishing,
    #[sea_orm(string_value = "copying")]
    Copying,
    #[sea_orm(string_value = "copy_refused")]
    CopyRefused,
    #[sea_orm(string_value = "checking")]
    Checking,
    #[sea_orm(string_value = "previous")]
    Previous,
    #[sea_orm(string_value = "starting")]
    Starting,
    #[sea_orm(string_value = "suspended")]
    Suspended,
    #[sea_orm(string_value = "superseded")]
    Superseded,
}

/// Where a deployment has got to, in pipeline order.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "deployment_status")]
#[serde(rename_all = "snake_case")]
pub enum DeploymentStatus {
    #[sea_orm(string_value = "queued")]
    Queued,
    #[sea_orm(string_value = "detecting")]
    Detecting,
    #[sea_orm(string_value = "building")]
    Building,
    #[sea_orm(string_value = "publishing")]
    Publishing,
    #[sea_orm(string_value = "releasing")]
    Releasing,
    #[sea_orm(string_value = "live")]
    Live,
    #[sea_orm(string_value = "failed")]
    Failed,
    #[sea_orm(string_value = "cancelled")]
    Cancelled,
}

impl DeploymentStatus {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Detecting => "detecting",
            Self::Building => "building",
            Self::Publishing => "publishing",
            Self::Releasing => "releasing",
            Self::Live => "live",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// How an image is built.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "builder")]
#[serde(rename_all = "snake_case")]
pub enum Builder {
    #[sea_orm(string_value = "buildpack")]
    Buildpack,
    #[sea_orm(string_value = "dockerfile")]
    Dockerfile,
}

impl Builder {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Buildpack => "buildpack",
            Self::Dockerfile => "dockerfile",
        }
    }
}

/// What detection found the repository to be.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "framework")]
#[serde(rename_all = "snake_case")]
pub enum Framework {
    #[sea_orm(string_value = "nextjs")]
    NextJs,
    #[sea_orm(string_value = "nuxt")]
    Nuxt,
    #[sea_orm(string_value = "laravel")]
    Laravel,
    #[sea_orm(string_value = "django")]
    Django,
    #[sea_orm(string_value = "rails")]
    Rails,
    #[sea_orm(string_value = "go")]
    Go,
    #[sea_orm(string_value = "node")]
    Node,
    #[sea_orm(string_value = "static")]
    Static,
    #[sea_orm(string_value = "dockerfile")]
    Dockerfile,
    #[sea_orm(string_value = "unknown")]
    Unknown,
}

impl Framework {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NextJs => "nextjs",
            Self::Nuxt => "nuxt",
            Self::Laravel => "laravel",
            Self::Django => "django",
            Self::Rails => "rails",
            Self::Go => "go",
            Self::Node => "node",
            Self::Static => "static",
            Self::Dockerfile => "dockerfile",
            Self::Unknown => "unknown",
        }
    }
}

/// Why an environment may not sleep, or `eligible` when it may.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "sleep_blocker")]
#[serde(rename_all = "snake_case")]
pub enum SleepBlocker {
    #[sea_orm(string_value = "eligible")]
    Eligible,
    #[sea_orm(string_value = "not_web")]
    NotWeb,
    #[sea_orm(string_value = "replica_floor")]
    ReplicaFloor,
    #[sea_orm(string_value = "always_warm")]
    AlwaysWarm,
    #[sea_orm(string_value = "profile_disabled")]
    ProfileDisabled,
}

impl SleepBlocker {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Eligible => "eligible",
            Self::NotWeb => "not_web",
            Self::ReplicaFloor => "replica_floor",
            Self::AlwaysWarm => "always_warm",
            Self::ProfileDisabled => "profile_disabled",
        }
    }
}

/// Which stream a build log line came from. `platform` lines are Ryokai's own.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum, Serialize, Deserialize,
)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "log_stream")]
#[serde(rename_all = "snake_case")]
pub enum LogStream {
    #[sea_orm(string_value = "stdout")]
    Stdout,
    #[sea_orm(string_value = "stderr")]
    Stderr,
    #[sea_orm(string_value = "platform")]
    Platform,
}

impl LogStream {
    /// The PostgreSQL label.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
            Self::Platform => "platform",
        }
    }
}
