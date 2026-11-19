use leptos::{html, prelude::*};

use super::marks::Stroke;

#[derive(Clone, Copy)]
struct Tab {
    key: &'static str,
    tab: &'static str,
    step: &'static str,
    claim: (&'static str, &'static str),
    note: &'static str,
}

const TABS: [Tab; 4] = [
    Tab {
        key: "config",
        tab: "No config",
        step: "Nothing to configure",
        claim: ("We read ", "your repo."),
        note: "No Dockerfile to write. No pipeline to maintain.",
    },
    Tab {
        key: "cedis",
        tab: "Cedis",
        step: "Priced where you are",
        claim: ("Every figure ", "is in cedis."),
        note: "Mobile money, or a card from your own bank.",
    },
    Tab {
        key: "live",
        tab: "Push to live",
        step: "One path, every time",
        claim: ("Push once, ", "live in a minute."),
        note: "Each release is an image you can go back to.",
    },
    Tab {
        key: "plain",
        tab: "Straight talk",
        step: "Including the bad part",
        claim: ("Sleeping apps ", "still pay rent."),
        note: "Compute stops. The disk does not. Here is what that costs.",
    },
];

#[component]
pub(super) fn Reasons() -> impl IntoView {
    let active = RwSignal::new(0usize);
    let current = move || TABS[active.get()];
    let track = NodeRef::<html::Div>::new();
    let pin = NodeRef::<html::Div>::new();
    let bar = NodeRef::<html::Span>::new();

    #[cfg(feature = "hydrate")]
    let show = {
        use leptos::leptos_dom::helpers::{request_animation_frame, window, window_event_listener};
        use std::{cell::Cell, rc::Rc};

        let reach = Rc::new(Cell::new(None::<(f64, f64)>));
        let reduced = window()
            .match_media("(prefers-reduced-motion: reduce)")
            .ok()
            .flatten()
            .is_some_and(|query| query.matches());

        let remeasure = {
            let reach = Rc::clone(&reach);
            Rc::new(move || {
                let (Some(outer), Some(inner)) = (track.get_untracked(), pin.get_untracked())
                else {
                    reach.set(None);
                    return;
                };
                let travel = f64::from(outer.offset_height() - inner.offset_height());
                if travel <= 0.0 {
                    reach.set(None);
                    return;
                }
                let top = window()
                    .get_computed_style(&inner)
                    .ok()
                    .flatten()
                    .and_then(|style| style.get_property_value("top").ok())
                    .and_then(|value| value.trim_end_matches("px").parse::<f64>().ok())
                    .unwrap_or(0.0);
                let start = outer.get_bounding_client_rect().top()
                    + window().scroll_y().unwrap_or(0.0)
                    - top;
                reach.set(Some((start, travel)));
            })
        };
        let paint = {
            let reach = Rc::clone(&reach);
            Rc::new(move || {
                let Some((start, travel)) = reach.get() else {
                    if let Some(progress) = bar.get_untracked() {
                        let _ = progress.set_attribute(
                            "style",
                            &format!("width:{}%", (active.get_untracked() + 1) * 100 / TABS.len()),
                        );
                    }
                    return;
                };
                let gone = ((window().scroll_y().unwrap_or(0.0) - start) / travel).clamp(0.0, 1.0);
                if let Some(progress) = bar.get_untracked() {
                    let _ = progress.set_attribute("style", &format!("width:{}%", gone * 100.0));
                }
                let next = ((gone * TABS.len() as f64).floor() as usize).min(TABS.len() - 1);
                active.set(next);
            })
        };

        request_animation_frame({
            let remeasure = Rc::clone(&remeasure);
            let paint = Rc::clone(&paint);
            move || {
                remeasure();
                paint();
            }
        });
        let on_scroll = window_event_listener(leptos::ev::scroll, {
            let paint = Rc::clone(&paint);
            move |_| paint()
        });
        let on_resize = window_event_listener(leptos::ev::resize, {
            let remeasure = Rc::clone(&remeasure);
            let paint = Rc::clone(&paint);
            move |_| {
                remeasure();
                paint();
            }
        });
        on_cleanup(move || {
            on_scroll.remove();
            on_resize.remove();
        });

        move |index: usize| {
            remeasure();
            let Some((start, travel)) = reach.get() else {
                active.set(index);
                return;
            };
            let options = web_sys::ScrollToOptions::new();
            options.set_top(start + travel / TABS.len() as f64 * (index as f64 + 0.5));
            options.set_behavior(if reduced {
                web_sys::ScrollBehavior::Auto
            } else {
                web_sys::ScrollBehavior::Smooth
            });
            window().scroll_to_with_scroll_to_options(&options);
        }
    };

    #[cfg(not(feature = "hydrate"))]
    let show = move |index: usize| active.set(index);

    view! {
        <section id="why" class="rx-light rx-reasons-section">
            <div class="rx-reasons-track" data-reasons-track node_ref=track>
                <div class="rx-reasons-pin" node_ref=pin>
                    <div class="rx-shell">
                        <div class="rx-reasons">
                            <div>
                                <h2 class="rx-headline">
                                    <span class="rx-stroke">
                                        "Why teams"
                                        <Stroke/>
                                    </span>
                                    <br/>
                                    "build on Ryokai"
                                </h2>

                                <div class="rx-reason__body">
                                    <p class="rx-reason__step rx-label">
                                        <b>{move || format!("{:02}", active.get() + 1)}</b>
                                        <i aria-hidden="true"></i>
                                        {move || current().step}
                                    </p>

                                    <h3 class="rx-reason__claim">
                                        {move || current().claim.0}<em>{move || current().claim.1}</em>
                                    </h3>

                                    <p class="rx-lede" style="margin-top:1.1rem">
                                        {move || current().note}
                                    </p>
                                </div>

                                <div class="rx-tabs" role="tablist" aria-label="Why teams build on Ryokai">
                                    {TABS.into_iter().enumerate().map(|(index, tab)| view! {
                                        <button
                                            type="button"
                                            role="tab"
                                            class="rx-tab"
                                            aria-selected=move || if active.get() == index { "true" } else { "false" }
                                            aria-controls=format!("rx-panel-{}", tab.key)
                                            id=format!("rx-tab-{}", tab.key)
                                            on:click={
                                                #[allow(clippy::clone_on_copy)]
                                                let show = show.clone();
                                                move |_| show(index)
                                            }
                                        >
                                            <b>{format!("{:02}", index + 1)}</b>
                                            {tab.tab}
                                        </button>
                                    }).collect_view()}
                                </div>

                                <div class="rx-progress" aria-hidden="true">
                                    <span node_ref=bar></span>
                                </div>
                            </div>

                            <div>
                                <div class="rx-desk__bar">
                                    <span class="rx-desk__wordmark">"Ryo"<b>"kai"</b></span>
                                    <span class="rx-label" style="color:var(--rx-on-light-dim)">
                                        "Deploy desk"
                                    </span>
                                    <span class="rx-desk__note">"Illustrative"</span>
                                </div>

                                <div class="rx-desk-stack">
                                    <div
                                        class="rx-desk"
                                        role="tabpanel"
                                        id="rx-panel-config"
                                        aria-labelledby="rx-tab-config"
                                        data-on=move || (active.get() == 0).then_some("")
                                        inert=move || active.get() != 0
                                    >
                                        <Conversation/>
                                    </div>
                                    <div
                                        class="rx-desk"
                                        role="tabpanel"
                                        id="rx-panel-cedis"
                                        aria-labelledby="rx-tab-cedis"
                                        data-on=move || (active.get() == 1).then_some("")
                                        inert=move || active.get() != 1
                                    >
                                        <Wallet/>
                                    </div>
                                    <div
                                        class="rx-desk"
                                        role="tabpanel"
                                        id="rx-panel-live"
                                        aria-labelledby="rx-tab-live"
                                        data-on=move || (active.get() == 2).then_some("")
                                        inert=move || active.get() != 2
                                    >
                                        <Pipeline/>
                                    </div>
                                    <div
                                        class="rx-desk"
                                        role="tabpanel"
                                        id="rx-panel-plain"
                                        aria-labelledby="rx-tab-plain"
                                        data-on=move || (active.get() == 3).then_some("")
                                        inert=move || active.get() != 3
                                    >
                                        <ColdStarts/>
                                    </div>
                                </div>
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </section>
    }
}

#[component]
fn Conversation() -> impl IntoView {
    view! {
        <div class="rx-msg">
            <span class="rx-msg__who">"YOU"</span>
            <div>
                <p class="rx-msg__name">"A developer"</p>
                <p class="rx-msg__text">
                    "It is a Django app with a Postgres database and a worker. What do I have to set up before it will run?"
                </p>
            </div>
        </div>

        <div class="rx-msg rx-msg--us">
            <span class="rx-msg__who">"RK"</span>
            <div>
                <p class="rx-msg__name">"Ryokai"</p>
                <p class="rx-msg__text">
                    "Nothing. We found "<mark>"manage.py"</mark>", so this builds with Gunicorn and starts on the port we hand it. The database is one click and the worker is a second process from the same image. "
                    <mark>"You approve the plan before anything runs."</mark>
                </p>
            </div>
        </div>

        <div class="rx-desk__foot">
            <span class="rx-tag">"Django"</span>
            <span class="rx-tag">"Postgres"</span>
            <span class="rx-tag">"Worker"</span>
            <span class="rx-desk__verdict">"Plan ready ✓"</span>
        </div>
    }
}

#[derive(Clone, Copy)]
struct WalletLine {
    label: &'static str,
    amount: &'static str,
    class: &'static str,
}

const WALLET_LINES: [WalletLine; 4] = [
    WalletLine {
        label: "Top-up · MTN MoMo",
        amount: "+₵100.00",
        class: "is-num ",
    },
    WalletLine {
        label: "Compute · nano, 18 days",
        amount: "−₵17.99",
        class: "is-num ",
    },
    WalletLine {
        label: "Storage · 4 GB",
        amount: "−₵0.19",
        class: "is-num is-charged",
    },
    WalletLine {
        label: "Asleep · 14 hours today",
        amount: "₵0.00",
        class: "is-num is-free",
    },
];

#[component]
fn Wallet() -> impl IntoView {
    view! {
        <div class="rx-desk__bar" style="margin-bottom:1.8rem">
            <strong style="font-weight:600">"Wallet"</strong>
            <span class="rx-label" style="margin-left:auto;color:var(--rx-on-dark-dim)">
                "Prepaid · cedis"
            </span>
        </div>

        <p class="rx-wallet__balance">"₵81.82"</p>
        <p class="rx-label" style="color:var(--rx-on-dark-dim)">"Balance"</p>

        <table class="rx-ledger" style="margin-top:2rem">
            <caption class="sr-only">"This month, so far"</caption>
            <tbody>
                {WALLET_LINES.into_iter().map(|line| view! {
                    <tr><td>{line.label}</td><td class=line.class>{line.amount}</td></tr>
                }).collect_view()}
            </tbody>
        </table>

        <p class="rx-msg__text" style="margin-top:1.6rem;max-width:48ch">
            "Top up from MTN MoMo, Telecel Cash or AT Money — or with a Visa or Mastercard from the bank where you already keep your money. The worst a bad month can cost you is what you put in it."
        </p>

        <div class="rx-desk__foot">
            <span class="rx-tag">"MTN MoMo"</span>
            <span class="rx-tag">"Telecel Cash"</span>
            <span class="rx-tag">"AT Money"</span>
            <span class="rx-desk__verdict">"No card on file ✓"</span>
        </div>
    }
}

const PIPELINE_STEPS: [(&str, &str); 5] = [
    ("Push", "To any branch you have connected"),
    ("Detect", "Framework, build command, start command"),
    ("Build", "One image, tagged and kept"),
    ("Release", "Swapped in when it answers"),
    ("Live", "Or rolled back to the one that worked"),
];

#[component]
fn Pipeline() -> impl IntoView {
    view! {
        <div class="rx-desk__bar" style="margin-bottom:1.8rem">
            <strong style="font-weight:600">"ama-studio/checkout"</strong>
            <span class="rx-label" style="margin-left:auto;color:var(--rx-on-dark-dim)">
                "main · release 0042"
            </span>
        </div>

        <ol class="rx-steps">
            {PIPELINE_STEPS.into_iter().map(|(title, detail)| view! {
                <li>
                    <i aria-hidden="true"></i>
                    <span><b>{title}</b><span>{detail}</span></span>
                </li>
            }).collect_view()}
        </ol>

        <div class="rx-desk__foot">
            <span class="rx-desk__verdict" style="margin-left:0">
                "54 seconds, start to finish"
            </span>
        </div>
    }
}

#[component]
fn ColdStarts() -> impl IntoView {
    view! {
        <p class="rx-msg__text" style="color:#fff;max-width:46ch">
            "Compute really does fall to nothing while your application sleeps. The disk and the database do not — they keep costing at the storage rate. That is the whole catch, and it is here rather than in a footnote."
        </p>

        <p class="rx-msg__text" style="margin-top:1.4rem;max-width:46ch">
            "The first request after a sleep waits. Here is how long, measured — not benchmarked on a good day."
        </p>

        <p class="rx-msg__text" style="margin-top:0.9rem;max-width:46ch">
            "Not enough wakes measured yet to publish a figure. This fills in from real traffic rather than from a benchmark run on a good day."
        </p>

        <div class="rx-desk__foot">
            <span class="rx-tag">"Compute stops"</span>
            <span class="rx-tag">"Storage charges"</span>
            <span class="rx-desk__verdict">"Both on this page ✓"</span>
        </div>
    }
}
