use leptos::{html, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub mark: &'static str,
    pub country: &'static str,
    pub city: &'static str,
    pub lat: f64,
    pub lon: f64,
    pub offset: (i32, i32),
}

pub const REGIONS: [Region; 8] = [
    Region {
        mark: "LOS",
        country: "NG",
        city: "Lagos",
        lat: 6.52,
        lon: 3.38,
        offset: (96, 40),
    },
    Region {
        mark: "NBO",
        country: "KE",
        city: "Nairobi",
        lat: -1.29,
        lon: 36.82,
        offset: (84, 20),
    },
    Region {
        mark: "JNB",
        country: "ZA",
        city: "Johannesburg",
        lat: -26.2,
        lon: 28.05,
        offset: (78, 50),
    },
    Region {
        mark: "LHR",
        country: "GB",
        city: "London",
        lat: 51.5,
        lon: -0.13,
        offset: (-108, -26),
    },
    Region {
        mark: "FRA",
        country: "DE",
        city: "Frankfurt",
        lat: 50.11,
        lon: 8.68,
        offset: (88, -34),
    },
    Region {
        mark: "JFK",
        country: "US",
        city: "New York",
        lat: 40.71,
        lon: -74.01,
        offset: (-112, -8),
    },
    Region {
        mark: "GRU",
        country: "BR",
        city: "Sao Paulo",
        lat: -23.55,
        lon: -46.63,
        offset: (-110, 36),
    },
    Region {
        mark: "SIN",
        country: "SG",
        city: "Singapore",
        lat: 1.35,
        lon: 103.82,
        offset: (86, 30),
    },
];

#[component]
fn Arrow() -> impl IntoView {
    view! {
        <svg width="16" height="12" viewBox="0 0 16 12" aria-hidden="true">
            <path d="M0 6h13.4M9.4 1.4 14 6l-4.6 4.6" fill="none" stroke="currentColor" stroke-width="1.5"/>
        </svg>
    }
}

#[component]
fn Stroke() -> impl IntoView {
    view! {
        <svg
            viewBox="0 0 424 34"
            preserveAspectRatio="none"
            aria-hidden="true"
        >
            <path d="M4 26C96 8 302 2 420 13" fill="none" stroke="currentColor" stroke-width="6" stroke-linecap="round"/>
        </svg>
    }
}

#[component]
fn Globe() -> impl IntoView {
    let host = NodeRef::<html::Div>::new();

    #[cfg(feature = "hydrate")]
    {
        host.on_load(|mount| crate::interop::init_globe(mount.into()));
        on_cleanup(move || {
            if let Some(host) = host.get_untracked() {
                crate::interop::dispose_globe(host.into());
            }
        });
    }

    view! {
        <div class="rx-globe" data-globe-host node_ref=host>
            <svg class="rx-globe__overlay" aria-hidden="true">
                {(0..=REGIONS.len()).map(|index| view! {
                    <line
                        data-leader
                        stroke="rgba(255,255,255,0.3)"
                        stroke-width="1"
                        style="opacity:0"
                        visibility=move || (index == 0).then_some("hidden")
                    />
                }).collect_view()}
                {(0..=REGIONS.len()).map(|index| view! {
                    <rect data-dot width="6" height="6" style="opacity:0" fill=if index == 0 { "#ffffff" } else { "#c08a5e" }/>
                }).collect_view()}
            </svg>
            <span class="rx-pin rx-pin--home" data-pin style="opacity:0">
                <span class="rx-pin__mark">"ACCRA"</span>
                <span class="rx-pin__code">"region 1"</span>
            </span>
            {REGIONS.into_iter().map(|region| view! {
                <span class="rx-pin" data-pin style="opacity:0">
                    <span class="rx-pin__mark">{region.mark}</span>
                    <span class="rx-pin__code">{region.country}</span>
                </span>
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn Hero() -> impl IntoView {
    view! {
        <section class="rx-hero rx-dark rx-screen">
            <div class="rx-shell">
                <div class="rx-hero__grid">
                    <div class="rx-hero__copy">
                        <h1 class="rx-display rx-hero__display">
                            "Your code"<br/>
                            "finds its "
                            <span class="rx-stroke">
                                <span class="rx-counter">"region."</span>
                                <Stroke/>
                            </span>
                        </h1>
                        <p class="rx-lede rx-hero__lede">
                            "Ryokai builds your repository, runs it a few milliseconds from Accra, and stops charging for compute the moment it goes idle."
                        </p>
                        <div class="rx-hero__actions">
                            <a class="rx-btn" href="/sign-up">"Start deploying" <Arrow/></a>
                            <a class="rx-btn rx-btn--ghost" href="#rates">"See the rates" <Arrow/></a>
                        </div>
                    </div>
                    <div class="rx-hero__stage"><Globe/></div>
                </div>
            </div>
        </section>
    }
}
