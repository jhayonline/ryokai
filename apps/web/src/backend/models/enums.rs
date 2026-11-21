//! PostgreSQL enum types used by the identity and tenancy entities.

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
