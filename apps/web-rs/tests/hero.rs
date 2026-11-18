use leptos::prelude::*;
use ryokai_web_ui::{
    app::UI_ROUTES,
    hero::{Hero, REGIONS},
    style::tailwind_input,
    ui::landing::LandingPage,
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
fn hero_models_every_reference_region() {
    let marks = REGIONS.iter().map(|region| region.mark).collect::<Vec<_>>();
    assert_eq!(
        marks,
        ["LOS", "NBO", "JNB", "LHR", "FRA", "JFK", "GRU", "SIN"]
    );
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
fn leptos_surface_declares_every_next_route() {
    assert_eq!(UI_ROUTES.len(), 18);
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
        "/:workspace",
        "/:workspace/new",
        "/:workspace/deployments",
        "/:workspace/deployments/:deployment_id",
        "/:workspace/projects/:project",
        "/:workspace/usage",
        "/:workspace/billing",
        "/:workspace/team",
        "/:workspace/settings",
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

    assert!(manifest.contains("tailwind-input-file = \"../web/src/app/globals.css\""));
    assert!(manifest.contains("style-file = \"../web/src/app/landing.css\""));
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
    assert!(html.contains("dashboard.ryokai.gh"));
    assert!(html.contains("Deployment complete"));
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
