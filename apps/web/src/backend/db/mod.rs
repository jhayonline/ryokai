//! The only sanctioned ways to reach the database from request-handling code.
//!
//! Tenant tables sit behind row-level security policies that compare rows against
//! `ryokai.workspace_id` and `ryokai.user_id`. Both read as NULL when unset, so a
//! query that runs without a scope sees no tenant rows instead of every tenant's rows.
//!
//! - [`scope`] opens a transaction carrying a tenant scope. Every tenant read and
//!   write goes through it.
//! - [`identity`] opens a transaction with no scope, for the identity and credential
//!   tables (`users`, `user_credentials`, `sessions`, `refresh_tokens`, and the
//!   verification and reset tokens), which have no policy because they are reached
//!   before any workspace is known.
//!
//! Services and repositories take [`scope::ScopedTx`] or [`identity::IdentityTx`],
//! never a bare `DatabaseConnection`, so the path a query takes is visible in its
//! signature.

pub mod identity;
pub mod scope;

pub use scope::Scope;
