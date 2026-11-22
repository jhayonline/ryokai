use leptos::prelude::*;

/// A calm stand-in for a site picture: the project's initial on a colour taken from
/// its name, so each project stays recognisable before it has a picture.
#[component]
pub fn Fallback(#[prop(into)] name: String, #[prop(optional)] small: bool) -> impl IntoView {
    let hue = name.bytes().fold(7u32, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(u32::from(byte))
    }) % 360;
    let initial = name
        .chars()
        .next()
        .map(|first| first.to_uppercase().collect::<String>())
        .unwrap_or_default();
    view! {
        <div
            aria-hidden="true"
            class="grid h-full w-full place-items-center"
            style=format!(
                "background: linear-gradient(135deg, hsl({hue} 38% 30%), hsl({} 45% 18%));",
                (hue + 40) % 360
            )
        >
            <span class=if small { "font-display text-lg font-semibold text-white/90" } else { "font-display text-6xl font-semibold text-white/90" }>{initial}</span>
        </div>
    }
}
