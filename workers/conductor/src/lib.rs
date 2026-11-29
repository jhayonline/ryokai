//! The controller, as a library so its database statements can be tested against real
//! Postgres (`workers/billing-db-tests`). What it is for is described in the binary.

pub mod certificates;
pub mod config;
pub mod desired;
pub mod hostnames;
pub mod metrics;
pub mod naming;
pub mod objects;
pub mod reconcile;
pub mod secrets;
pub mod sizes;
pub mod store;
