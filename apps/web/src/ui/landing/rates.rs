use leptos::prelude::*;

use super::marks::Stroke;

#[derive(Clone, Copy)]
struct Rate {
    resource: &'static str,
    shape: &'static str,
    price: &'static str,
    quoted_per: &'static str,
    asleep: &'static str,
    asleep_class: &'static str,
}

const METERED: [Rate; 19] = [
    Rate {
        resource: "Compute",
        shape: "nano",
        price: "₵29.99",
        quoted_per: "month",
        asleep: "₵0.00",
        asleep_class: "is-num is-free",
    },
    Rate {
        resource: "Compute",
        shape: "micro",
        price: "₵60.00",
        quoted_per: "month",
        asleep: "₵0.00",
        asleep_class: "is-num is-free",
    },
    Rate {
        resource: "Compute",
        shape: "small",
        price: "₵120.00",
        quoted_per: "month",
        asleep: "₵0.00",
        asleep_class: "is-num is-free",
    },
    Rate {
        resource: "Compute",
        shape: "medium",
        price: "₵240.00",
        quoted_per: "month",
        asleep: "₵0.00",
        asleep_class: "is-num is-free",
    },
    Rate {
        resource: "Compute",
        shape: "large",
        price: "₵479.99",
        quoted_per: "month",
        asleep: "₵0.00",
        asleep_class: "is-num is-free",
    },
    Rate {
        resource: "Builds",
        shape: "—",
        price: "₵0.0300",
        quoted_per: "minute",
        asleep: "—",
        asleep_class: "is-num is-free",
    },
    Rate {
        resource: "Database",
        shape: "nano",
        price: "₵29.99",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Database",
        shape: "micro",
        price: "₵60.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Database",
        shape: "small",
        price: "₵120.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Database",
        shape: "medium",
        price: "₵240.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Database",
        shape: "large",
        price: "₵479.99",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Cache",
        shape: "nano",
        price: "₵29.99",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Cache",
        shape: "micro",
        price: "₵60.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Cache",
        shape: "small",
        price: "₵120.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Always-warm",
        shape: "nano",
        price: "₵29.99",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Always-warm",
        shape: "micro",
        price: "₵60.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Always-warm",
        shape: "small",
        price: "₵120.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Always-warm",
        shape: "medium",
        price: "₵240.00",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
    Rate {
        resource: "Always-warm",
        shape: "large",
        price: "₵479.99",
        quoted_per: "month",
        asleep: "charged",
        asleep_class: "is-num is-charged",
    },
];

const PLANNED: [(&str, &str, &str); 2] = [
    ("Storage", "₵1.49", "GB-month"),
    ("Bandwidth", "₵0.6000", "GB"),
];

#[component]
pub(super) fn Rates() -> impl IntoView {
    view! {
        <section id="rates" class="rx-light rx-band" style="scroll-margin-top:5rem">
            <div class="rx-shell">
                <div class="rx-rates">
                    <div class="rx-rates__intro">
                        <h2 class="rx-headline">
                            "What it "
                            <span class="rx-stroke">
                                "costs"
                                <Stroke/>
                            </span>
                        </h2>

                        <p class="rx-lede" style="margin-top:1.8rem">
                            "Compute is quoted per 30-day month and billed by the minute, for as long as your app runs. Static sites have no compute charge."
                        </p>

                        <p class="rx-rates__catch" style="margin-top:2rem">
                            "Sleep is not switched on yet, so a running app is charged even when nobody is using it. When it can sleep, its compute will cost nothing while it is asleep, but its databases will still be charged. Always-warm cannot be bought yet. That is the whole catch, and it is on this page rather than in a footnote."
                        </p>
                    </div>

                    <div>
                        <table class="rx-ledger">
                            <caption class="sr-only">"Ryokai rates in Ghana cedis"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Resource"</th>
                                    <th scope="col">"Size"</th>
                                    <th scope="col" class="is-num">"Price"</th>
                                    <th scope="col" class="is-num">"Asleep, once on"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {METERED.into_iter().map(|rate| view! {
                                    <tr>
                                        <td>{rate.resource}</td>
                                        <td class="is-quiet">{rate.shape}</td>
                                        <td class="is-num">
                                            {rate.price}
                                            <span class="is-quiet">" / "{rate.quoted_per}</span>
                                        </td>
                                        <td class=rate.asleep_class>{rate.asleep}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>

                        <div class="rx-rates__planned">
                            <p class="rx-label">"Priced, not yet counted"</p>
                            <p>
                                "Published so you can work out a bill before committing to anything. Nothing accrues against them yet."
                            </p>
                            <ul>
                                {PLANNED.into_iter().map(|(resource, price, quoted_per)| view! {
                                    <li>
                                        {resource}
                                        <b>{price}</b>
                                        <span class="is-quiet">"/ "{quoted_per}</span>
                                    </li>
                                }).collect_view()}
                            </ul>
                        </div>
                    </div>
                </div>
            </div>
        </section>
    }
}
