//! The balance warning at the top of every page, and what went wrong with a top-up.
//!
//! As with an app's state, the words are all made here, on the server.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use super::{actions::load_balance, app_state::Refreshed};

/// When usage is charged. Usage and Billing both say it, so that they cannot differ: the
/// meter records closed minutes and the treasury settles them, each on a short cycle.
pub(super) const CHARGED: &str = "Usage is measured by the minute, and part of a minute counts as a whole one. It usually comes out of your balance within a few minutes.";

/// The balance is low, or the apps are paused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceNotice {
    /// Whether the apps have stopped, rather than might.
    pub paused: bool,
    pub title: String,
    pub text: String,
    /// What the viewer may do about it, as a label and a link.
    pub action: (String, String),
}

/// What there is to warn about, if anything. Wrapped, because a server function that
/// returned the notice itself could not tell "nothing to say" from "not available".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceState {
    pub notice: Option<BalanceNotice>,
}

/// A payment that did not go through.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedTopUp {
    pub title: String,
    pub text: String,
    /// The amount and channel to try again with. None when paying again could be paying
    /// twice.
    pub again: Option<(String, String)>,
}

/// The warning, kept up to date when the viewer comes back to the tab: they may have
/// been paying in another.
#[component]
pub(super) fn BalanceBanner(workspace: String, initial: BalanceState) -> impl IntoView {
    let shown = Refreshed::new(initial, move || load_balance(workspace.clone()));
    let state = Signal::derive(move || shown.value.get());
    view! { <BalanceWarning state linked=true/> }
}

#[component]
pub(super) fn BalanceWarning(
    #[prop(into)] state: Signal<BalanceState>,
    /// Whether to link to Billing: not from Billing itself.
    linked: bool,
) -> impl IntoView {
    view! {
        // Always there, so that a screen reader hears it change.
        <div role="status">
            {move || state.get().notice.map(|notice| {
                let class = if notice.paused { "balance balance--paused" } else { "balance" };
                view! {
                    <div class=class>
                        <p class="balance__words">
                            <strong class="balance__title">{notice.title}</strong>
                            " "
                            {notice.text}
                        </p>
                        {linked.then(|| {
                            let (label, href) = notice.action;
                            view! { <a href=href class="btn btn--ghost balance__action">{label}</a> }
                        })}
                    </div>
                }
            })}
        </div>
    }
}

#[cfg(feature = "ssr")]
pub(crate) mod words {
    use super::{BalanceNotice, BalanceState, FailedTopUp};
    use crate::{
        backend::services::billing::{Balance, Standing},
        ui::console::actions::server::cedis,
    };

    pub fn pesewas(amount: i64) -> String {
        cedis(amount.saturating_mul(1_000_000))
    }

    /// `can_top_up` is whether the viewer's role may, and payments are set up.
    pub fn state(balance: Balance, workspace: &str, can_top_up: bool) -> BalanceState {
        let amount = pesewas(balance.pesewas);
        let (title, text) = match balance.standing {
            Standing::Fine => return BalanceState::default(),
            Standing::Low => (
                format!("Your balance is low: {amount}."),
                "Your apps stop if it runs out. Their data is kept.".to_owned(),
            ),
            // Not because the balance is empty, or no longer.
            Standing::Paused if balance.pesewas > 0 => (
                "Your apps are paused.".to_owned(),
                format!(
                    "Your balance is {amount}, so it is not empty. If it was just topped up, your apps should start again soon. If they stay paused, tell Ryokai. Their data is kept, and databases still cost money."
                ),
            ),
            Standing::Paused => {
                // It can be below zero, because databases go on costing money. Then any
                // top-up is not enough.
                let enough = if balance.pesewas < 0 {
                    format!(
                        "A top-up has to be more than {} for them to start again.",
                        pesewas(-balance.pesewas)
                    )
                } else {
                    "They start again after a top-up.".to_owned()
                };
                (
                    "Your apps are paused because the balance ran out.".to_owned(),
                    format!(
                        "It is now {amount}. {enough} Their data is kept, and databases still cost money."
                    ),
                )
            }
        };
        let label = if can_top_up { "Top up" } else { "See billing" };
        BalanceState {
            notice: Some(BalanceNotice {
                paused: balance.standing == Standing::Paused,
                title,
                text: if can_top_up {
                    text
                } else {
                    format!("{text} Only an owner can top up.")
                },
                action: (label.to_owned(), format!("/{workspace}/billing")),
            }),
        }
    }

    /// Whether the provider took a different amount from the one asked for. The
    /// treasury records that as a failure, but the customer has paid.
    fn wrong_amount(reason: Option<&str>) -> bool {
        reason.is_some_and(|reason| reason.starts_with("provider confirmed "))
    }

    /// A failed top-up's status in the list.
    pub fn failed_status(reason: Option<&str>) -> &'static str {
        if wrong_amount(reason) {
            "paid amount did not match"
        } else {
            "failed"
        }
    }

    /// `channel` is its name as shown, and its value.
    pub fn failed(amount: i64, channel: (&str, &str), reason: Option<&str>) -> FailedTopUp {
        let (name, value) = channel;
        let shown = pesewas(amount);
        if wrong_amount(reason) {
            return FailedTopUp {
                title: format!("Your {shown} top-up by {name} could not be added."),
                text: "The payment provider reported a different amount. Do not pay again. Tell Ryokai, so that the payment can be checked.".to_owned(),
                again: None,
            };
        }
        FailedTopUp {
            title: format!("Your {shown} top-up by {name} did not go through."),
            // A provider can report a success after a failure, and it is then added.
            text: "It has not been added to your balance. If money left your account, wait, because it may still be added. If no money left, you can try again.".to_owned(),
            again: Some((
                format!("{}.{:02}", amount / 100, amount % 100),
                value.to_owned(),
            )),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn notice(pesewas: i64, standing: Standing, can_top_up: bool) -> Option<BalanceNotice> {
            state(Balance { pesewas, standing }, "ama", can_top_up).notice
        }

        #[test]
        fn nothing_is_said_when_there_is_nothing_to_warn_about() {
            assert_eq!(notice(5_000, Standing::Fine, true), None);
            // A new workspace starts here.
            assert_eq!(notice(0, Standing::Fine, true), None);
        }

        #[test]
        fn a_low_balance_says_how_much_is_left_and_what_happens() {
            let low = notice(420, Standing::Low, true).unwrap();
            assert!(!low.paused);
            assert_eq!(low.title, "Your balance is low: ₵4.20.");
            assert!(low.text.contains("stop if it runs out"));
            assert_eq!(low.action, ("Top up".into(), "/ama/billing".into()));
        }

        #[test]
        fn someone_who_cannot_top_up_is_told_who_can() {
            let low = notice(420, Standing::Low, false).unwrap();
            assert!(low.text.ends_with("Only an owner can top up."));
            assert_eq!(low.action.0, "See billing");
        }

        #[test]
        fn a_balance_below_zero_says_how_much_is_enough() {
            let paused = notice(-1_050, Standing::Paused, true).unwrap();
            assert!(paused.paused);
            assert!(paused.text.contains("It is now −₵10.50."));
            assert!(paused.text.contains("more than ₵10.50"));
            let empty = notice(0, Standing::Paused, true).unwrap();
            assert!(empty.text.contains("start again after a top-up"));
        }

        #[test]
        fn a_pause_with_money_left_does_not_say_to_top_up() {
            let paused = notice(5_000, Standing::Paused, true).unwrap();
            assert_eq!(paused.title, "Your apps are paused.");
            assert!(!paused.text.contains("ran out") && !paused.text.contains("has to be"));
        }

        #[test]
        fn a_failed_payment_can_be_tried_again_but_not_one_that_was_paid() {
            let momo = ("MTN Mobile Money", "mtn_momo");
            let failed_one = failed(1_205, momo, Some("failed"));
            assert_eq!(failed_one.again, Some(("12.05".into(), "mtn_momo".into())));
            assert!(failed_one.text.contains("it may still be added"));

            let reason = Some("provider confirmed 4000 pesewas for a 5000 pesewa top-up");
            let paid = failed(5_000, momo, reason);
            assert_eq!(paid.again, None);
            assert!(paid.text.contains("Do not pay again"));
            assert_eq!(failed_status(reason), "paid amount did not match");
            assert_eq!(failed_status(Some("failed")), "failed");
        }
    }
}
