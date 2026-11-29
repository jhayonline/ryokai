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

/// SQL: whether the datastore `d` has a connection string its application reads.
///
/// From the moment it is available until steward has finished taking it away: its
/// database name is cleared only after the connection string is gone.
///
/// Shared because three workers decide from it whether a release's check needs data of
/// its own. If they disagreed, a check would wait for data nobody is preparing.
pub const CONNECTED_DATASTORE: &str = "((d.status = 'available' AND d.deleted_at IS NULL) \
     OR (d.deleted_at IS NOT NULL AND d.database_name <> ''))";

/// The longest a build Job may run, in seconds.
///
/// Shared because it bounds two things that must agree: forge gives it to the cluster
/// as the Job's deadline, and the meter never charges a build for longer than it.
pub const BUILD_DEADLINE_SECONDS: i64 = 1800;
