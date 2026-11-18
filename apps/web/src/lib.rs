#![recursion_limit = "512"]

//! Ryokai's Rust web interface, including its hydrated landing-page interactions.

pub mod app;
pub mod hero;
pub mod style;
pub mod ui;

#[cfg(feature = "hydrate")]
mod interop;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use app::App;
    leptos::mount::hydrate_body(App);
}
