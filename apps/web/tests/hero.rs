use leptos::prelude::*;
use ryokai_web_ui::{
    hero::{Hero, REGIONS},
    style::tailwind_input,
    ui::landing::LandingPage,
    ui_app::UI_ROUTES,
};

fn render_hero() -> String {
    let owner = Owner::new();
    owner.with(|| view! { <Hero/> }.to_html())
}

#[test]
fn hero_ssr_preserves_the_reference_copy_and_actions() {
    let html = render_hero();

    assert!(html.contains("Your code"));
    assert!(html.contains("finds its "));
    assert!(html.contains(">region.<"));
    assert!(html.contains("Ryokai builds your repository"));
    assert!(html.contains("href=\"/sign-up\""));
    assert!(html.contains("href=\"#rates\""));
    assert!(html.contains("data-globe-host"));
}

#[test]
fn hero_models_ten_distinct_african_countries_across_all_four_regions() {
    let african_regions = &REGIONS[..10];
    let countries = african_regions
        .iter()
        .map(|region| region.country)
        .collect::<std::collections::BTreeSet<_>>();
    let marks = african_regions
        .iter()
        .map(|region| region.mark)
        .collect::<Vec<_>>();

    assert_eq!(countries.len(), 10);
    assert_eq!(
        marks,
        [
            "DSS", "ACC", "LOS", "CMN", "CAI", "ADD", "NBO", "DAR", "JNB", "WDH"
        ]
    );
}

#[test]
fn hero_adds_the_requested_global_routes_after_africa() {
    let marks = REGIONS[10..]
        .iter()
        .map(|region| region.mark)
        .collect::<Vec<_>>();

    assert_eq!(REGIONS.len(), 20);
    assert_eq!(
        marks,
        [
            "GRU", "JFK", "SIN", "LHR", "FRA", "YYZ", "NRT", "PVG", "ICN", "SVO"
        ]
    );
}

#[test]
fn hero_exposes_rust_region_coordinates_to_the_globe() {
    let html = render_hero();

    assert_eq!(html.matches("data-region").count(), REGIONS.len());
    for region in REGIONS {
        assert!(html.contains(&format!("data-mark=\"{}\"", region.mark)));
        assert!(html.contains(&format!("data-lat=\"{}\"", region.lat)));
        assert!(html.contains(&format!("data-lon=\"{}\"", region.lon)));
    }
}

#[test]
fn generated_tailwind_input_owns_the_exact_hero_tokens() {
    let input = tailwind_input();
    assert!(input.contains("@import \"tailwindcss\" source(none)"));
    assert!(input.contains("--rx-void: #121214"));
    assert!(input.contains("--rx-coffee: #6f4e37"));
    assert!(input.contains("prefers-reduced-motion"));
    assert!(input.contains("animation-timeline: view()"));
}

#[test]
fn hero_ssr_hides_globe_overlays_until_the_first_projection() {
    let html = render_hero();

    assert_eq!(html.matches("data-pin").count(), REGIONS.len() + 1);
    assert_eq!(html.matches("data-dot").count(), REGIONS.len() + 1);
    assert!(html.matches("opacity:0").count() >= (REGIONS.len() + 1) * 3);
    assert!(!html.contains("rx-globe__fallback"));
}

#[test]
fn hero_sequences_every_hidden_route_for_the_accra_reveal() {
    let html = render_hero();

    for index in 0..REGIONS.len() {
        assert!(html.contains(&format!("data-reveal-order=\"{index}\"")));
    }
}

#[test]
fn hero_starts_the_globe_centered_on_africa() {
    let html = render_hero();

    assert!(html.contains("data-initial-longitude=\"20\""));
}

#[test]
fn hero_replays_the_route_reveal_every_five_seconds() {
    let html = render_hero();

    assert!(html.contains("data-route-loop-seconds=\"5\""));
}

#[test]
fn leptos_surface_declares_every_next_route() {
    assert_eq!(UI_ROUTES.len(), 20);
    for route in [
        "/",
        "/sign-in",
        "/sign-up",
        "/forgot-password",
        "/reset-password",
        "/verify-email",
        "/accept-invitation",
        "/dashboard",
        "/dashboard/no-workspace",
        "/dashboard/github/setup",
        "/:workspace",
        "/:workspace/new",
        "/:workspace/deployments",
        "/:workspace/deployments/:deployment_id",
        "/:workspace/projects/:project",
        "/:workspace/usage",
        "/:workspace/billing",
        "/:workspace/team",
        "/:workspace/settings",
        "/:workspace/audit",
    ] {
        assert!(UI_ROUTES.contains(&route), "missing route {route}");
    }
}

#[test]
fn tailwind_input_reuses_the_reference_design_system() {
    let input = tailwind_input();
    assert!(input.contains("--color-cedi: #0d6b45"));
    assert!(input.contains(".console__body"));
    assert!(input.contains(".rx-reasons"));
}

#[test]
fn cargo_leptos_watch_builds_the_reference_stylesheet() {
    let manifest = include_str!("../Cargo.toml");

    assert!(manifest.contains("tailwind-input-file = \"assets/globals.tailwind\""));
    assert!(!manifest.contains("style-file"));
}

#[test]
fn landing_ssr_exposes_the_reference_interaction_contracts() {
    let owner = Owner::new();
    let html = owner.with(|| view! { <LandingPage/> }.to_html());

    assert!(html.contains("data-scroll-argument"));
    assert!(html.contains("data-reasons-track"));
    assert!(html.contains("id=\"rx-drawer\""));
    assert!(!html.contains("rx-nav__rule"));
    assert!(html.contains("data-back-to-top"));
    assert!(html.contains("aria-label=\"Back to top\""));
    assert_eq!(html.matches("data-framework-index").count(), 12);
    assert!(html.contains("data-deployment-showcase"));
    // A real build log, in a size for phones and one for everything else.
    for image in ["build-log.webp", "build-log-phone.webp"] {
        assert!(
            html.contains(&format!("/assets/landing/{image}")),
            "{image}"
        );
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("public/assets/landing")
            .join(image);
        assert_eq!(&std::fs::read(file).unwrap()[8..12], b"WEBP", "{image}");
    }
    assert!(html.contains("Revision 3 is serving."));
    for invented in ["dashboard.ryokai.gh", "Railpack", "1m 08s", "258 lines"] {
        assert!(!html.contains(invented), "{invented} is still there");
    }
    assert!(!html.contains("class=\"rx-form\""));
}

#[test]
fn answers_render_as_a_complete_staggered_wall() {
    let owner = Owner::new();
    let html = owner.with(|| view! { <LandingPage/> }.to_html());

    assert!(html.contains("data-answer-wall"));
    assert_eq!(html.matches("data-answer-column").count(), 4);
    assert_eq!(html.matches("data-answer-card").count(), 12);
    assert!(html.contains("What developers ask about"));
    assert!(html.contains("Do I have to write a Dockerfile?"));
    assert!(html.contains("Who do I talk to when something is wrong?"));
    assert!(html.contains("How long can I keep my logs?"));
    assert_eq!(html.matches("data-synthetic-profile").count(), 12);
    assert_eq!(html.matches("data-stack-badge").count(), 12);
    assert!(html.contains("Illustrative profiles"));
    assert!(html.contains("@BaobabWorks"));
    assert!(html.contains("aria-label=\"Rust\""));
}

#[test]
fn back_to_top_is_compact_and_has_a_directional_hover_sequence() {
    let owner = Owner::new();
    let html = owner.with(|| view! { <LandingPage/> }.to_html());

    assert!(html.contains("size-11"));
    assert!(!html.contains("size-14"));
    assert_eq!(html.matches("data-back-to-top-arrow").count(), 2);
    assert!(html.contains("group-hover:-translate-y-8"));
    assert!(html.contains("group-hover:translate-y-0"));
}

#[test]
fn globe_assets_live_in_the_cargo_leptos_public_tree() {
    let public = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("public");
    let land = std::fs::metadata(public.join("assets/land-mask.bin"))
        .expect("the land mask must survive cargo-leptos rebuilds");
    let three = std::fs::metadata(public.join("vendor/three.module.bin"))
        .expect("the Three.js bundle must survive cargo-leptos rebuilds");

    assert!(land.len() > 1_000);
    assert!(three.len() > 10_000);
}

#[test]
fn the_landing_page_promises_only_what_there_is() {
    let owner = Owner::new();
    let html = owner.with(|| view! { <LandingPage/> }.to_html());

    assert!(html.contains("Sleep is not switched on yet"));
    assert!(html.contains("storage is not charged yet"));
    for wrong in [
        "the moment it goes idle",
        "the minute the last request",
        "storage rate",
        "approve",
        "54 seconds",
        "p95",
        "FastAPI App",
        "mix.exs",
        "bun.lock",
        "Thirty days",
        "One click to stop",
        "/api/notify",
        "href=\"/privacy\"",
        "href=\"https://x.com\"",
    ] {
        assert!(!html.contains(wrong), "{wrong}");
    }
    assert_eq!(html.matches("data-framework-index").count(), 12);

    // The price form is an ordinary one, and each place it can come back to exists.
    assert!(html.contains("action=\"/api/price-alerts\" method=\"post\""));
    for said in ["saved", "invalid", "failed"] {
        assert!(
            html.contains(&format!("id=\"price-alerts-{said}\"")),
            "{said}"
        );
    }
}
