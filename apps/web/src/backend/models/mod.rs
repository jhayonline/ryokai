//! SeaORM entities for the identity and tenancy tables.
//!
//! Hand-written rather than generated: `db/migration` is the schema's only source of
//! truth, and `tests/entity_schema.rs` fails when an entity drifts from it. Entities
//! are persistence shapes only; they never reach Leptos components or API responses.

pub mod enums;
pub mod workspaces;
pub mod members;
pub mod wallets;
pub mod users;
pub mod user_credentials;
pub mod sessions;
pub mod refresh_tokens;
pub mod email_verification_tokens;
pub mod password_reset_tokens;
pub mod audit_log_entries;
