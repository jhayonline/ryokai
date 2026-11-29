//! What a named compute size means in Kubernetes terms.
//!
//! Sizes are named rather than numeric so pricing can be a table in cedis per hour,
//! and so changing what `micro` means is one edit here rather than a reprice of every
//! environment that chose it.

use k8s_openapi::api::core::v1::ResourceRequirements;
use k8s_openapi::apimachinery::pkg::api::resource::Quantity;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub memory_mi: u32,
    pub cpu_milli: u32,
}

/// Unknown sizes fall to the smallest rather than the largest: a bad lookup should
/// under-serve one environment, not hand it the biggest box on the cluster.
#[must_use]
pub fn resolve(size: &str) -> Size {
    match size {
        "micro" => Size {
            memory_mi: 512,
            cpu_milli: 250,
        },
        "small" => Size {
            memory_mi: 1024,
            cpu_milli: 500,
        },
        "medium" => Size {
            memory_mi: 2048,
            cpu_milli: 1000,
        },
        "large" => Size {
            memory_mi: 4096,
            cpu_milli: 2000,
        },
        _ => Size {
            memory_mi: 256,
            cpu_milli: 100,
        },
    }
}

impl Size {
    /// Requests and limits set equal, which puts the pod in Kubernetes' Guaranteed
    /// class.
    ///
    /// Bursting above the request would be free performance for whoever happens to
    /// share a node, and unexplainable to everyone else on it. A customer who picks
    /// `micro` gets exactly micro, and the bill says the same.
    #[must_use]
    pub fn requirements(self) -> ResourceRequirements {
        let mut amounts = BTreeMap::new();
        amounts.insert("cpu".to_owned(), Quantity(format!("{}m", self.cpu_milli)));
        amounts.insert(
            "memory".to_owned(),
            Quantity(format!("{}Mi", self.memory_mi)),
        );

        ResourceRequirements {
            requests: Some(amounts.clone()),
            limits: Some(amounts),
            claims: None,
        }
    }
}

/// The namespace quota for a whole environment.
///
/// Headroom above the sum of its processes, because a rolling update runs an extra
/// pod for a moment and a quota tight to the steady state would block every deploy.
#[must_use]
pub fn quota_for(total: Size, pod_count: i32) -> BTreeMap<String, Quantity> {
    let mut hard = BTreeMap::new();

    hard.insert(
        "requests.cpu".to_owned(),
        Quantity(format!("{}m", total.cpu_milli * 2)),
    );
    hard.insert(
        "requests.memory".to_owned(),
        Quantity(format!("{}Mi", total.memory_mi * 2)),
    );
    hard.insert(
        "limits.cpu".to_owned(),
        Quantity(format!("{}m", total.cpu_milli * 2)),
    );
    hard.insert(
        "limits.memory".to_owned(),
        Quantity(format!("{}Mi", total.memory_mi * 2)),
    );
    hard.insert("pods".to_owned(), Quantity((pod_count * 2 + 2).to_string()));
    hard.insert(
        "persistentvolumeclaims".to_owned(),
        Quantity("4".to_owned()),
    );
    hard.insert("services".to_owned(), Quantity("4".to_owned()));
    // One for each set of variables still in use, one for each custom domain's
    // certificate, and the datastores'. Sets wait for a rollout to finish before they
    // are removed, so a few can build up. Too few here stops the next release.
    hard.insert("secrets".to_owned(), Quantity("50".to_owned()));

    hard
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn every_named_size_resolves() {
        for name in ["nano", "micro", "small", "medium", "large"] {
            let size = resolve(name);
            assert!(size.memory_mi >= 256, "{name} resolved too small");
            assert!(size.cpu_milli >= 100, "{name} resolved too small");
        }
    }

    #[test]
    fn sizes_increase_monotonically() {
        let names = ["nano", "micro", "small", "medium", "large"];
        let sizes: Vec<Size> = names.iter().map(|n| resolve(n)).collect();

        for pair in sizes.windows(2) {
            let (smaller, larger) = (pair[0], pair[1]);
            assert!(larger.memory_mi > smaller.memory_mi);
            assert!(larger.cpu_milli > smaller.cpu_milli);
        }
    }

    // A typo in a size name must not hand someone the largest box on the cluster.
    #[test]
    fn an_unknown_size_resolves_to_the_smallest() {
        assert_eq!(resolve("enormous"), resolve("nano"));
        assert_eq!(resolve(""), resolve("nano"));
    }

    #[test]
    fn requests_equal_limits() {
        let requirements = resolve("small").requirements();

        assert_eq!(requirements.requests, requirements.limits);
        assert_eq!(
            requirements.requests.as_ref().and_then(|r| r.get("memory")),
            Some(&Quantity("1024Mi".to_owned()))
        );
        assert_eq!(
            requirements.limits.as_ref().and_then(|r| r.get("cpu")),
            Some(&Quantity("500m".to_owned()))
        );
    }

    #[test]
    fn quota_leaves_room_for_a_rolling_update() {
        let quota = quota_for(resolve("small"), 1);

        // Twice the steady state: a deploy briefly runs the old pod and the new one,
        // and a quota tight to the steady state blocks every deploy instead.
        assert_eq!(
            quota.get("requests.memory"),
            Some(&Quantity("2048Mi".to_owned()))
        );
        assert_eq!(quota.get("pods"), Some(&Quantity("4".to_owned())));
    }
}
