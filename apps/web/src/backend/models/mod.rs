//! SeaORM entities.
//!
//! Hand-written rather than generated: `db/migration` is the schema's only source of
//! truth, and `tests/entity_schema.rs` fails when an entity drifts from it. Entities
//! are persistence shapes only; they never reach Leptos components or API responses.

pub mod artifacts;
pub mod audit_log_entries;
pub mod deployment_log_lines;
pub mod deployments;
pub mod email_verification_tokens;
pub mod enums;
pub mod environments;
pub mod git_sources;
pub mod github_installations;
pub mod members;
pub mod password_reset_tokens;
pub mod projects;
pub mod refresh_tokens;
pub mod revisions;
pub mod sessions;
pub mod user_credentials;
pub mod users;
pub mod wallets;
pub mod workspaces;
