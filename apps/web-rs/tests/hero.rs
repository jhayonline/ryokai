use leptos::prelude::*;
use ryokai_web_ui::{app::App, hero::REGIONS, style::tailwind_input};

#[test]
fn hero_ssr_preserves_the_reference_copy_and_actions() {
    let html = view! { <App/> }.to_html();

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
    assert!(input.contains("animation-timeline:view()"));
}

#[test]
fn hero_ssr_hides_globe_overlays_until_the_first_projection() {
    let html = view! { <App/> }.to_html();

    assert_eq!(html.matches("data-pin").count(), REGIONS.len() + 1);
    assert_eq!(html.matches("data-dot").count(), REGIONS.len() + 1);
    assert!(html.matches("opacity:0").count() >= (REGIONS.len() + 1) * 3);
    assert!(!html.contains("rx-globe__fallback"));
}
