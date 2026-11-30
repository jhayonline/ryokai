//! Pictures of people and workspaces: showing one, and choosing one in the settings.

use leptos::prelude::*;

use super::actions::{PictureChanged, change_picture};

/// Where pictures are. The version makes each new one a new address.
#[cfg(feature = "ssr")]
pub(crate) mod address {
    use sea_orm::prelude::Uuid;

    pub(crate) fn logo(workspace: &str, version: &Uuid) -> String {
        format!("/api/workspaces/{workspace}/logo.png?v={version}")
    }

    pub(crate) fn person(workspace: &str, person: &Uuid, version: &Uuid) -> String {
        format!("/api/workspaces/{workspace}/people/{person}/avatar.png?v={version}")
    }
}

/// What the viewer's picture and the workspace's logo were changed to while this page
/// is open. The outer `None` means that nothing was changed, the inner one that it was
/// removed.
#[derive(Clone, Copy, Default)]
pub(super) struct Changed {
    pub person: RwSignal<Option<Option<String>>>,
    pub logo: RwSignal<Option<Option<String>>>,
}

impl Changed {
    /// The picture now, given the one the page was loaded with.
    pub(super) fn latest(
        which: impl Fn(Self) -> RwSignal<Option<Option<String>>>,
        loaded: Option<String>,
    ) -> Signal<Option<String>> {
        let changed = use_context::<Self>().map(which);
        Signal::derive(move || {
            changed
                .and_then(|changed| changed.get())
                .unwrap_or_else(|| loaded.clone())
        })
    }
}

/// A picture, or the first letter of the name without one. The name is always beside
/// it, so a screen reader is not told it twice.
#[component]
pub(super) fn Avatar(
    class: &'static str,
    #[prop(into)] name: String,
    #[prop(into)] picture: Signal<Option<String>>,
) -> impl IntoView {
    let initial = name
        .chars()
        .next()
        .map(|first| first.to_uppercase().collect::<String>())
        .unwrap_or_default();
    view! {
        <span class=class aria-hidden="true">
            {move || match picture.get() {
                Some(src) => view! {
                    <img src=src alt="" width="256" height="256" decoding="async" class="avatar__image"/>
                }.into_any(),
                None => initial.clone().into_any(),
            }}
        </span>
    }
}

/// The viewer's own picture, or the workspace's logo, and what can be done with it.
#[component]
pub(super) fn PictureSetting(
    logo: bool,
    workspace: String,
    name: String,
    picture: Option<String>,
    can_change: bool,
) -> impl IntoView {
    let shown = Changed::latest(
        move |changed| if logo { changed.logo } else { changed.person },
        picture,
    );
    let changed = use_context::<Changed>();
    let busy = RwSignal::new(false);
    let confirming = RwSignal::new(false);
    // Whether it went well, and what to say.
    let said = RwSignal::new(None::<(bool, &'static str)>);
    let problem = RwSignal::new(None::<String>);
    // Choosing one needs the app, which may still be downloading.
    let ready = RwSignal::new(false);
    Effect::new(move |_| ready.set(true));

    let send = Callback::new(move |image: String| {
        let workspace = workspace.clone();
        let removing = image.is_empty();
        busy.set(true);
        leptos::task::spawn_local(async move {
            let answer = change_picture(workspace, logo, image)
                .await
                .unwrap_or_else(|_| PictureChanged {
                    problem: Some(
                        "Something went wrong on our side. Try again in a moment.".to_owned(),
                    ),
                    address: None,
                });
            busy.set(false);
            if answer.problem.is_some() {
                problem.set(answer.problem);
                return;
            }
            confirming.set(false);
            said.set(Some((true, if removing { "Removed." } else { "Saved." })));
            if let Some(changed) = changed {
                let which = if logo { changed.logo } else { changed.person };
                which.set(Some(answer.address));
            }
        });
    });
    let failed = Callback::new(move |()| {
        busy.set(false);
        said.set(Some((
            false,
            "That file could not be opened as a picture. Try a PNG, JPEG or WebP under 20 MB.",
        )));
    });
    let choose = move |event: leptos::ev::Event| {
        said.set(None);
        problem.set(None);
        confirming.set(false);
        busy.set(true);
        shrink::chosen(&event, logo, send, failed, busy);
    };

    let title = if logo {
        "Workspace logo"
    } else {
        "Your picture"
    };
    let text = if logo {
        "Shown beside the workspace's name to everyone in it. The whole logo is kept, and a square one looks best."
    } else {
        "Shown beside your name to people in your workspaces. It is cut to a square around its middle."
    };
    let question = if logo {
        "Remove the logo? The workspace's first letter is shown instead."
    } else {
        "Remove your picture? Your first letter is shown instead."
    };
    let class = if logo {
        "picture__now picture__now--logo"
    } else {
        "picture__now"
    };

    view! {
        <section class="setting">
            <div class="setting__body">
                <h2 class="setting__title">{title}</h2>
                <p class="setting__text">{text}</p>
                <div class="picture">
                    <Avatar class name picture=shown/>
                    {can_change.then(|| view! {
                        <div class="picture__actions">
                            <label class="btn btn--ghost picture__choose">
                                <input
                                    type="file"
                                    accept="image/png,image/jpeg,image/webp"
                                    class="sr-only"
                                    aria-label=if logo { "Choose a workspace logo" } else { "Choose your picture" }
                                    disabled=move || !ready.get() || busy.get()
                                    on:change=choose
                                />
                                {move || if busy.get() {
                                    "Saving…"
                                } else if shown.get().is_some() {
                                    "Choose another"
                                } else {
                                    "Choose a picture"
                                }}
                            </label>
                            {move || shown.get().is_some().then(|| view! {
                                <button
                                    type="button"
                                    class="px-2 text-sm text-fail underline decoration-rule hover:decoration-fail"
                                    aria-expanded=move || confirming.get().to_string()
                                    on:click=move |_| confirming.update(|open| *open = !*open)
                                >
                                    "Remove"
                                </button>
                            })}
                        </div>
                    })}
                </div>
                {move || confirming.get().then(|| view! {
                    <div class="mt-4 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail/5 px-4 py-3">
                        <p class="basis-full text-sm text-ink sm:flex-1">{question}</p>
                        <button
                            type="button"
                            class="btn btn--danger"
                            disabled=move || busy.get()
                            on:click=move |_| {
                                said.set(None);
                                problem.set(None);
                                send.run(String::new());
                            }
                        >
                            {if logo { "Remove logo" } else { "Remove picture" }}
                        </button>
                        <button type="button" class="text-sm text-ink-soft hover:text-ink" on:click=move |_| confirming.set(false)>
                            "Cancel"
                        </button>
                    </div>
                })}
                <div role="status">
                    {move || said.get().filter(|(fine, _)| *fine).map(|(_, words)| view! {
                        <p class="mt-4 text-base text-ink-soft">{words}</p>
                    })}
                </div>
                <div role="alert">
                    {move || problem
                        .get()
                        .or_else(|| said.get().filter(|(fine, _)| !fine).map(|(_, words)| words.to_owned()))
                        .map(|words| view! { <p class="mt-4 text-base text-fail">{words}</p> })}
                </div>
            </div>
            <div class="setting__foot">
                {if can_change {
                    "PNG, JPEG or WebP, under 20 MB. It is made small before it is sent, so it uses little data, and a photo's location is left out."
                } else {
                    "Changing the logo needs the maintainer role."
                }}
            </div>
        </section>
    }
}

/// Makes the chosen file a small square PNG, in the browser: a phone's photo can be
/// several megabytes, and drawing it again leaves out where it was taken.
mod shrink {
    use leptos::prelude::*;

    #[cfg(feature = "hydrate")]
    const SIDE: u32 = 256;
    #[cfg(feature = "hydrate")]
    const MOST: f64 = 20.0 * 1024.0 * 1024.0;

    #[cfg(not(feature = "hydrate"))]
    pub(super) fn chosen(
        _: &leptos::ev::Event,
        _: bool,
        _: Callback<String>,
        _: Callback<()>,
        _: RwSignal<bool>,
    ) {
    }

    /// Runs one of `send`, with the picture in base64, and `failed`. Neither if nothing
    /// was chosen.
    #[cfg(feature = "hydrate")]
    pub(super) fn chosen(
        event: &leptos::ev::Event,
        whole: bool,
        send: Callback<String>,
        failed: Callback<()>,
        busy: RwSignal<bool>,
    ) {
        use wasm_bindgen::{JsCast as _, closure::Closure};

        let input = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok());
        let file = input
            .as_ref()
            .and_then(web_sys::HtmlInputElement::files)
            .and_then(|files| files.get(0));
        // So that choosing the same file again is noticed.
        if let Some(input) = input {
            input.set_value("");
        }
        let Some(file) = file else {
            busy.set(false);
            return;
        };
        if file.size() > MOST {
            failed.run(());
            return;
        }
        let (Ok(address), Ok(image)) = (
            web_sys::Url::create_object_url_with_blob(&file),
            web_sys::HtmlImageElement::new(),
        ) else {
            failed.run(());
            return;
        };

        let done = address.clone();
        let opened = image.clone();
        let on_load = Closure::once_into_js(move || {
            let picture = draw(&opened, whole);
            let _ = web_sys::Url::revoke_object_url(&done);
            match picture {
                Some(picture) => send.run(picture),
                None => failed.run(()),
            }
        });
        let done = address.clone();
        let on_error = Closure::once_into_js(move || {
            let _ = web_sys::Url::revoke_object_url(&done);
            failed.run(());
        });
        image.set_onload(Some(on_load.unchecked_ref()));
        image.set_onerror(Some(on_error.unchecked_ref()));
        image.set_src(&address);
    }

    #[cfg(feature = "hydrate")]
    fn draw(image: &web_sys::HtmlImageElement, whole: bool) -> Option<String> {
        use wasm_bindgen::JsCast as _;

        let canvas = document()
            .create_element("canvas")
            .ok()?
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .ok()?;
        canvas.set_width(SIDE);
        canvas.set_height(SIDE);
        let context = canvas
            .get_context("2d")
            .ok()??
            .dyn_into::<web_sys::CanvasRenderingContext2d>()
            .ok()?;
        let (x, y, width, height) = super::fit(
            f64::from(image.natural_width()),
            f64::from(image.natural_height()),
            f64::from(SIDE),
            whole,
        )?;
        context
            .draw_image_with_html_image_element_and_dw_and_dh(image, x, y, width, height)
            .ok()?;
        canvas
            .to_data_url()
            .ok()?
            .strip_prefix("data:image/png;base64,")
            .map(str::to_owned)
    }
}

/// Where to draw a picture in a square: all of it, or enough to fill the square around
/// its middle.
#[cfg(any(feature = "hydrate", test))]
fn fit(width: f64, height: f64, side: f64, whole: bool) -> Option<(f64, f64, f64, f64)> {
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    let (across, down) = (side / width, side / height);
    let scale = if whole {
        across.min(down)
    } else {
        across.max(down)
    };
    let (width, height) = (width * scale, height * scale);
    Some(((side - width) / 2.0, (side - height) / 2.0, width, height))
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn a_logo_is_kept_whole_and_a_photo_fills_the_square() {
        assert_eq!(
            fit(512.0, 256.0, 256.0, true),
            Some((0.0, 64.0, 256.0, 128.0))
        );
        assert_eq!(
            fit(512.0, 256.0, 256.0, false),
            Some((-128.0, 0.0, 512.0, 256.0))
        );
        assert_eq!(
            fit(64.0, 128.0, 256.0, false),
            Some((0.0, -128.0, 256.0, 512.0))
        );
        // An SVG may have no size of its own.
        assert_eq!(fit(0.0, 0.0, 256.0, true), None);
    }
}
