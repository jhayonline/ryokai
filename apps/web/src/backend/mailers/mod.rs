//! Outbound mail. Each mailer renders templates kept beside it and queues the
//! message on the `mailer` queue.

pub mod auth;
pub mod team;
