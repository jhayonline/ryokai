//! What to do with a build whose builder stopped partway.
//!
//! The build runs in its own Job, which does not stop when the builder does, so
//! restarting or updating the builder need not cost a customer their build.

/// The build's Job, as it bears on taking the build over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobFound {
    /// Building, or built, the commit the deployment records.
    Matching,
    /// Left from an earlier attempt at another commit. Its result would be released
    /// under the wrong one.
    Other,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing has run yet, so start from the beginning.
    Queue,
    /// Follow the Job to its end, or read how it ended, then publish.
    Follow,
    /// The build succeeded and only its image is still to be recorded.
    Publish,
    /// The build ran and there is nothing left to say how it ended.
    Fail,
}

#[must_use]
pub fn next(status: &str, build_started: bool, job: JobFound) -> Next {
    match (status, job) {
        ("publishing", _) => Next::Publish,
        ("building", JobFound::Matching) => Next::Follow,
        _ if !build_started => Next::Queue,
        _ => Next::Fail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_that_had_not_started_is_queued_again() {
        for job in [JobFound::Missing, JobFound::Other] {
            assert_eq!(next("detecting", false, job), Next::Queue);
            assert_eq!(next("building", false, job), Next::Queue);
        }
        // Not yet inspected this time, so whatever Job exists is an earlier one's.
        assert_eq!(next("detecting", false, JobFound::Matching), Next::Queue);
    }

    #[test]
    fn a_job_for_the_recorded_commit_is_followed() {
        // Including one created just before its start could be recorded.
        assert_eq!(next("building", false, JobFound::Matching), Next::Follow);
        assert_eq!(next("building", true, JobFound::Matching), Next::Follow);
    }

    #[test]
    fn a_finished_build_is_published_whether_or_not_its_job_is_left() {
        for job in [JobFound::Matching, JobFound::Other, JobFound::Missing] {
            assert_eq!(next("publishing", true, job), Next::Publish);
        }
    }

    #[test]
    fn a_started_build_is_never_run_twice() {
        for job in [JobFound::Missing, JobFound::Other] {
            assert_eq!(next("building", true, job), Next::Fail);
            assert_eq!(next("detecting", true, job), Next::Fail);
        }
    }
}
