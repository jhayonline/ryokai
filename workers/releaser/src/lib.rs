//! The release step's work, as a library so it can be tested against real Postgres
//! (`workers/billing-db-tests`). What the release step is for is described in the
//! binary.

pub mod metrics;
pub mod store;

use anyhow::Result;
use chrono::Utc;
use store::{Awaiting, Store, Variables};

/// Releases every deployment whose image is ready.
pub async fn promote_ready(
    store: &mut Store,
    region: &str,
    gauges: &metrics::Metrics,
) -> Result<()> {
    for work in store.promotable(region).await? {
        match store.promote(&work).await {
            Ok(Some((revision_id, version))) => {
                tracing::info!(
                    deployment = %work.deployment_id,
                    revision = %revision_id,
                    version,
                    "promoted"
                );
                gauges.promotions.increment();
                store
                    .log(
                        work.workspace_id,
                        work.deployment_id,
                        &format!("Released as revision {version}. Starting it up."),
                    )
                    .await?;
            }
            Ok(None) => {
                tracing::info!(deployment = %work.deployment_id, "cancelled before it was released");
            }
            Err(error) => {
                // Left in `releasing` rather than failed: the artifact exists and the
                // next pass can try again. Failing a deployment whose image is
                // perfectly good would throw away a build somebody paid for.
                tracing::error!(deployment = %work.deployment_id, "could not promote: {error:#}");
            }
        }
    }

    Ok(())
}

/// Marks released deployments live once they serve, and takes back those that do not.
pub async fn confirm_or_roll_back(
    store: &mut Store,
    region: &str,
    deadline: chrono::Duration,
    gauges: &metrics::Metrics,
) -> Result<()> {
    let waiting = store.awaiting(region).await?;
    gauges.awaiting_readiness.set(waiting.len() as u64);

    for work in waiting {
        if is_serving(&work) {
            store.mark_live(work.deployment_id).await?;
            store
                .log(
                    work.workspace_id,
                    work.deployment_id,
                    &format!("Revision {} is serving.", work.revision_version),
                )
                .await?;
            gauges.confirmations.increment();
            tracing::info!(deployment = %work.deployment_id, "live");
            continue;
        }

        // Somebody else moved the environment on — a newer deploy, or a rollback by
        // hand. This deployment is no longer what production is meant to be, and
        // rolling anything back on its behalf would undo their decision.
        if work.active_revision_id != Some(work.revision_id) {
            store
                .log(
                    work.workspace_id,
                    work.deployment_id,
                    "Superseded by a newer release.",
                )
                .await?;
            store
                .fail_in_place(work.deployment_id, "Superseded by a newer release.")
                .await?;
            continue;
        }

        if Utc::now() - work.promoted_at < deadline {
            continue;
        }

        // What Kubernetes said, when it said anything. "Did not become ready" on its own
        // tells a developer only that something is wrong.
        let cause = store
            .failure_detail(work.revision_id)
            .await?
            .unwrap_or_else(|| format!("not ready within {} seconds", deadline.num_seconds()));

        // Never moved again. The customer chose this revision, often to get away from
        // another, and any we picked could be worse. Or the release step did, to take
        // back a deploy, and its only other choice is variables that were replaced. Nothing needs to move to keep the
        // site up: Kubernetes keeps what was serving until the new pods are ready, and
        // keeps trying to start them.
        if work.is_rollback {
            // Said first: the customer may have rolled back because of a fault in the
            // very revision their visitors are still getting.
            let serving = store
                .still_serving(&work)
                .await?
                .map_or_else(String::new, |version| {
                    format!(" Revision {version} is still serving.")
                });
            let advice = match store.variables(&work).await? {
                Variables::Old => {
                    "It has old variables, so a password may be out of date: try again with \
                     the current ones, deploy, or roll back to another revision."
                }
                Variables::Changed => {
                    "If your current variables are the problem, change them and try again, \
                     or roll back with the old ones. You can also deploy."
                }
                Variables::NeverChanged => {
                    "You can try again, deploy, or roll back to another revision."
                }
            };
            // The advice before the cause: a long cause is cut short, and the advice
            // must not be.
            let reason = format!(
                "Revision {version} has not started.{serving} The environment is still \
                 set to revision {version} and will use it if it starts. {advice} \
                 Cause: {cause}",
                version = work.revision_version,
            );
            store.fail_in_place(work.deployment_id, &reason).await?;
            store
                .log(work.workspace_id, work.deployment_id, &reason)
                .await?;
            tracing::warn!(deployment = %work.deployment_id, "a rollback did not start; left in place");
            continue;
        }

        // Moved on since it was listed. The next pass closes it as superseded.
        let Some((returned, reason)) = store.take_back(&work, &cause).await? else {
            continue;
        };
        store
            .log(work.workspace_id, work.deployment_id, &reason)
            .await?;

        tracing::warn!(deployment = %work.deployment_id, ?returned, "rolled back");
    }

    Ok(())
}

/// Whether this deployment's revision is the one serving.
///
/// Both halves matter: the controller reporting the environment running, and the
/// environment still pointing at *this* revision. Running alone would call a
/// deployment live when a newer one had already replaced it.
fn is_serving(work: &Awaiting) -> bool {
    work.environment_status == "running" && work.active_revision_id == Some(work.revision_id)
}
