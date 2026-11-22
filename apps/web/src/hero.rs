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

pub const REGIONS: [Region; 20] = [
    // ── WEST
    Region {
        mark: "DSS",
        country: "SN",
        city: "Dakar",
        lat: 14.7167,
        lon: -17.4677,
        offset: (-120, 10),
    },
    Region {
        mark: "ACC",
        country: "GH",
        city: "Accra",
        lat: 5.6037,
        lon: -0.1870,
        offset: (-130, 40),
    },
    Region {
        mark: "LOS",
        country: "NG",
        city: "Lagos",
        lat: 6.5244,
        lon: 3.3792,
        offset: (-120, 80),
    },
    // ── NORTH
    Region {
        mark: "CMN",
        country: "MA",
        city: "Casablanca",
        lat: 33.5731,
        lon: -7.5898,
        offset: (-110, -50),
    },
    Region {
        mark: "CAI",
        country: "EG",
        city: "Cairo",
        lat: 30.0444,
        lon: 31.2357,
        offset: (100, -50),
    },
    // ── EAST
    Region {
        mark: "ADD",
        country: "ET",
        city: "Addis Ababa",
        lat: 9.0192,
        lon: 38.7525,
        offset: (110, -10),
    },
    Region {
        mark: "NBO",
        country: "KE",
        city: "Nairobi",
        lat: -1.2921,
        lon: 36.8219,
        offset: (120, 30),
    },
    Region {
        mark: "DAR",
        country: "TZ",
        city: "Dar es Salaam",
        lat: -6.7924,
        lon: 39.2083,
        offset: (120, 70),
    },
    // ── SOUTH
    Region {
        mark: "JNB",
        country: "ZA",
        city: "Johannesburg",
        lat: -26.2041,
        lon: 28.0473,
        offset: (110, 80),
    },
    Region {
        mark: "WDH",
        country: "NA",
        city: "Windhoek",
        lat: -22.5609,
        lon: 17.0658,
        offset: (-120, 90),
    },
    // ── GLOBAL
    Region {
        mark: "GRU",
        country: "BR",
        city: "Sao Paulo",
        lat: -23.5505,
        lon: -46.6333,
        offset: (-110, 36),
    },
    Region {
        mark: "JFK",
        country: "US",
        city: "New York",
        lat: 40.7128,
        lon: -74.0060,
        offset: (-112, -8),
    },
    Region {
        mark: "SIN",
        country: "SG",
        city: "Singapore",
        lat: 1.3521,
        lon: 103.8198,
        offset: (86, 30),
    },
    Region {
        mark: "LHR",
        country: "GB",
        city: "London",
        lat: 51.5074,
        lon: -0.1278,
        offset: (-108, -26),
    },
    Region {
        mark: "FRA",
        country: "DE",
        city: "Frankfurt",
        lat: 50.1109,
        lon: 8.6821,
        offset: (88, -34),
    },
    Region {
        mark: "YYZ",
        country: "CA",
        city: "Toronto",
        lat: 43.6532,
        lon: -79.3832,
        offset: (-115, 32),
    },
    Region {
        mark: "NRT",
        country: "JP",
        city: "Tokyo",
        lat: 35.6762,
        lon: 139.6503,
        offset: (96, -24),
    },
    Region {
        mark: "PVG",
        country: "CN",
        city: "Shanghai",
        lat: 31.2304,
        lon: 121.4737,
        offset: (96, 12),
    },
    Region {
        mark: "ICN",
        country: "KR",
        city: "Seoul",
        lat: 37.5665,
        lon: 126.9780,
        offset: (96, 44),
    },
    Region {
        mark: "SVO",
        country: "RU",
        city: "Moscow",
        lat: 55.7558,
        lon: 37.6173,
        offset: (98, -56),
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

/// The globe: Ryokai's regions as a point cloud, with arcs leaving Accra.
///
/// `compact` is the console's small version: the same globe, routes and motion,
/// without the name tags, which would crowd it at that size.
#[component]
pub fn Globe(#[prop(optional)] compact: bool) -> impl IntoView {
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
        <div
            class=if compact { "rx-globe rx-globe--compact" } else { "rx-globe" }
            data-globe-host
            data-initial-longitude=20
            data-route-loop-seconds=5
            node_ref=host
        >
            <svg class="rx-globe__overlay" aria-hidden="true">
                {(0..=REGIONS.len()).map(|index| view! {
                    <line
                        data-leader
                        stroke="var(--rx-coffee-bright)"
                        stroke-opacity="0.68"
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
            {REGIONS.into_iter().enumerate().map(|(reveal_order, region)| view! {
                <span
                    class="rx-pin"
                    data-pin
                    data-region
                    data-reveal-order=reveal_order
                    data-mark=region.mark
                    data-lat=region.lat
                    data-lon=region.lon
                    data-offset-x=region.offset.0
                    data-offset-y=region.offset.1
                    style="opacity:0"
                >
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
