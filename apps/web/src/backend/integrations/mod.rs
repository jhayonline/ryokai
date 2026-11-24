//! Adapters for services outside the database: GitHub, Valkey, mail and payment
//! providers.

pub mod github;
pub mod payments;
pub mod rate_limit;
pub mod storage;
