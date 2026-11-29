//! Types and infrastructure shared by every Ryokai worker.
//!
//! Shared Rust domain types. Keep these definitions aligned with the SQL contract
//! in `db/SCHEMA.md`.

mod generated;
pub mod metrics;
pub mod naming;
pub mod redact;
pub mod wire;

pub use generated::domain;

/// The longest a build Job may run, in seconds.
///
/// Shared because it bounds two things that must agree: forge gives it to the cluster
/// as the Job's deadline, and the meter never charges a build for longer than it.
pub const BUILD_DEADLINE_SECONDS: i64 = 1800;
