//! What may sleep, as a rule somebody can read.
//!
//! "Eligible applications" is a phrase that has to survive contact with a customer
//! asking why theirs is not one, so the rule is written here as a function with a
//! named reason for every refusal — and the dashboard shows that reason before they
//! deploy rather than after they wonder.
//!
//! No database and no cluster: this is policy, and policy should be checkable by
//! reading it.

/// Why an environment will not sleep, or that nothing is stopping it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    Eligible,
    NotWeb,
    ReplicaFloor,
    AlwaysWarm,
    ProfileDisabled,
}

impl Blocker {
    /// The value Postgres and the wire use.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eligible => "eligible",
            Self::NotWeb => "not_web",
            Self::ReplicaFloor => "replica_floor",
            Self::AlwaysWarm => "always_warm",
            Self::ProfileDisabled => "profile_disabled",
        }
    }

    #[must_use]
    pub const fn sleeps(self) -> bool {
        matches!(self, Self::Eligible)
    }
}

/// What the rule needs to know about one process.
#[derive(Debug, Clone, Copy)]
pub struct Process<'a> {
    pub process_type: &'a str,
    pub replica_floor: i32,
    /// True when the customer is paying to keep it warm.
    pub reserved: bool,
}

/// Whether this process may be scaled to zero when nothing is asking for it.
///
/// The order of these checks is the order a person would explain them in. A worker is
/// refused first because no request could ever wake it — that is a property of the
/// thing, not a setting — and reserved capacity is named before the replica floor it
/// implies, because "you are paying for this" is a better answer than "the floor is
/// one".
#[must_use]
pub fn blocker(profile_sleep_eligible: bool, process: Process<'_>) -> Blocker {
    if process.process_type != "web" {
        return Blocker::NotWeb;
    }

    if !profile_sleep_eligible {
        return Blocker::ProfileDisabled;
    }

    if process.reserved {
        return Blocker::AlwaysWarm;
    }

    if process.replica_floor > 0 {
        return Blocker::ReplicaFloor;
    }

    Blocker::Eligible
}

/// How long without a request before sleeping, clamped to something defensible.
///
/// A threshold under a minute turns every quiet moment into a cold start for the next
/// visitor, which is how scale-to-zero earns its bad reputation. A threshold over a
/// day is not scale-to-zero, it is a daily restart.
#[must_use]
pub const fn idle_threshold(configured_seconds: i32) -> i32 {
    const MINIMUM: i32 = 60;
    const MAXIMUM: i32 = 86_400;

    if configured_seconds < MINIMUM {
        MINIMUM
    } else if configured_seconds > MAXIMUM {
        MAXIMUM
    } else {
        configured_seconds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web(floor: i32) -> Process<'static> {
        Process {
            process_type: "web",
            replica_floor: floor,
            reserved: false,
        }
    }

    #[test]
    fn a_web_process_with_no_floor_sleeps() {
        assert_eq!(blocker(true, web(0)), Blocker::Eligible);
        assert!(blocker(true, web(0)).sleeps());
    }

    #[test]
    fn a_worker_never_sleeps_whatever_else_is_set() {
        // There is no request that could wake it. This is a property of the process,
        // not a setting, which is why it is checked before anything configurable.
        for process_type in ["worker", "scheduler"] {
            let process = Process {
                process_type,
                replica_floor: 0,
                reserved: false,
            };
            assert_eq!(blocker(true, process), Blocker::NotWeb);
        }
    }

    #[test]
    fn paying_to_stay_warm_is_named_as_that() {
        // Not as a replica floor, even though it implies one. "You are paying for
        // this" is an answer; "the floor is one" invites a support ticket asking who
        // set it.
        let reserved = Process {
            process_type: "web",
            replica_floor: 1,
            reserved: true,
        };

        assert_eq!(blocker(true, reserved), Blocker::AlwaysWarm);
    }

    #[test]
    fn a_floor_above_zero_keeps_it_running() {
        assert_eq!(blocker(true, web(1)), Blocker::ReplicaFloor);
        assert_eq!(blocker(true, web(3)), Blocker::ReplicaFloor);
    }

    #[test]
    fn a_profile_can_switch_sleeping_off() {
        assert_eq!(blocker(false, web(0)), Blocker::ProfileDisabled);
    }

    #[test]
    fn every_refusal_has_a_name_and_only_one_means_yes() {
        for blocker in [
            Blocker::NotWeb,
            Blocker::ReplicaFloor,
            Blocker::AlwaysWarm,
            Blocker::ProfileDisabled,
        ] {
            assert!(!blocker.sleeps(), "{} should not sleep", blocker.as_str());
            assert_ne!(blocker.as_str(), "eligible");
        }

        assert!(Blocker::Eligible.sleeps());
    }

    #[test]
    fn an_idle_threshold_is_held_to_something_defensible() {
        // A few seconds makes every quiet moment a cold start for the next visitor,
        // which is how this feature earns its bad reputation. A week is not
        // scale-to-zero, it is a weekly restart.
        assert_eq!(idle_threshold(600), 600);
        assert_eq!(idle_threshold(5), 60);
        assert_eq!(idle_threshold(0), 60);
        assert_eq!(idle_threshold(-30), 60);
        assert_eq!(idle_threshold(1_000_000), 86_400);
    }
}
