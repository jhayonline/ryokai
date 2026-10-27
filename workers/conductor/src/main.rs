//! The Kubernetes controller.
//!
//! Reads desired state from Postgres and makes the cluster match it, then reads the
//! cluster back and records what it saw. Postgres stays authoritative: this process
//! holds no state of its own, so it can be restarted at any point in a reconcile
//! without losing or duplicating anything.

mod config;
mod desired;
mod naming;
mod objects;
mod secrets;
mod sizes;
mod store;

fn main() {
    println!("conductor");
}
