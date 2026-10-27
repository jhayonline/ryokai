//! Types and infrastructure shared by every Ryokai worker.
//!
//! The domain module is generated from `packages/contracts`, which is the single
//! source of truth for the shape of every entity the API and the workers exchange.
//! Run `bun run generate` at the repository root after changing the contract.

pub mod domain;
