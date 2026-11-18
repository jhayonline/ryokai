//! Ryokai's Rust web interface.

pub mod app;
pub mod hero;
pub mod style;

#[cfg(feature = "hydrate")]
mod interop;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use app::App;
    leptos::mount::hydrate_body(App);
}
