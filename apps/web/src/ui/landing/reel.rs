use leptos::prelude::*;

use super::marks::Stroke;

#[derive(Clone, Copy)]
struct Fact {
    term: &'static str,
    detail: &'static str,
}

#[derive(Clone, Copy)]
struct Stage {
    stage: &'static str,
    trace: &'static str,
    title: &'static str,
    tags: [&'static str; 2],
    facts: [Fact; 3],
}

const STAGES: [Stage; 3] = [
    Stage {
        stage: "Build",
        trace: "github app · per repository",
        title: "Your repo, read and built",
        tags: ["No Dockerfile", "Immutable release"],
        facts: [
            Fact {
                term: "Detected",
                detail: "Next.js",
            },
            Fact {
                term: "Build",
                detail: "Every line logged",
            },
            Fact {
                term: "Output",
                detail: "A saved image",
            },
        ],
    },
    Stage {
        stage: "Run",
        trace: "accra-1",
        title: "Live in Accra",
        tags: ["Live logs", "Checked first"],
        facts: [
            Fact {
                term: "Region",
                detail: "accra-1",
            },
            Fact {
                term: "Switches",
                detail: "Once it answers",
            },
            Fact {
                term: "App logs",
                detail: "Live",
            },
        ],
    },
    Stage {
        stage: "Sleep",
        trace: "not switched on yet",
        title: "Sleep is not switched on yet",
        tags: ["Not on yet", "Databases still charge"],
        facts: [
            Fact {
                term: "Running apps",
                detail: "Charged",
            },
            Fact {
                term: "Databases",
                detail: "Charged",
            },
            Fact {
                term: "Static sites",
                detail: "No compute charge",
            },
        ],
    },
];

const FRAMEWORK_NAMES: [&str; 12] = [
    "Next.js",
    "Vite",
    "Django",
    "Rails",
    "Go",
    "Laravel",
    "HTML",
    "SvelteKit",
    "Astro",
    "Nuxt",
    "Dockerfile",
    "Node",
];

#[component]
pub(super) fn Reel() -> impl IntoView {
    view! {
        <section id="work" class="rx-dark rx-screen rx-band" style="scroll-margin-top:5rem">
            <div class="rx-shell">
                <h2 class="rx-headline" style="margin-bottom:clamp(2rem, 4vw, 3.5rem)">
                    "How a "
                    <span class="rx-stroke">
                        "deploy"
                        <Stroke/>
                    </span>
                    " goes"
                </h2>
            </div>

            <Marquee/>

            <div class="rx-shell" style="margin-top:clamp(2.5rem, 5vw, 5rem)">
                <div class="rx-reel">
                    {STAGES.into_iter().enumerate().map(|(index, item)| view! {
                        <article
                            class="rx-deploy"
                            style=format!("top:calc(5.5rem + {}rem)", index as f32 * 2.2)
                        >
                            <div class="rx-deploy__plate">
                                <span class="rx-preview__chip">{item.stage}</span>
                                <span class="rx-deploy__ghost" aria-hidden="true">
                                    {item.stage}" "{item.stage}" "{item.stage}
                                </span>
                                <span class="rx-deploy__mark">{item.stage}</span>
                            </div>

                            <div class="rx-deploy__panel">
                                <p class="rx-label rx-deploy__meta">
                                    "Stage "{format!("{:02}", index + 1)}" · "{item.trace}
                                </p>

                                <h3 class="rx-deploy__title">{item.title}</h3>

                                <div class="rx-deploy__tags">
                                    {item.tags.into_iter().map(|tag| view! {
                                        <span class="rx-tag">{tag}</span>
                                    }).collect_view()}
                                </div>

                                <dl class="rx-deploy__facts">
                                    {item.facts.into_iter().map(|fact| view! {
                                        <div><dt>{fact.term}</dt><dd>{fact.detail}</dd></div>
                                    }).collect_view()}
                                </dl>
                            </div>
                        </article>
                    }).collect_view()}
                </div>
            </div>
        </section>
    }
}

#[component]
fn Marquee() -> impl IntoView {
    view! {
        <div class="rx-marquee" aria-hidden="true">
            <div class="rx-marquee__track">
                {(0..24).map(|index| {
                    let name = FRAMEWORK_NAMES[index % FRAMEWORK_NAMES.len()];
                    let class = if index % 5 == 3 {
                        "rx-chip rx-chip--inverse"
                    } else {
                        "rx-chip"
                    };
                    view! { <span class=class>{name}</span> }
                }).collect_view()}
            </div>
        </div>
    }
}
