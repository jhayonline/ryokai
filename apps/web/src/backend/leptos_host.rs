use axum::{
    Json, Router as AxumRouter,
    body::Body,
    http::{HeaderValue, Request, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use leptos::{config::LeptosOptions, prelude::*};
use leptos_axum::generate_route_list;
use loco_rs::app::AppContext;
use serde::Serialize;
use tower_http::services::ServeDir;

use crate::ui_app::App;

#[derive(Serialize)]
struct ApiNotFound {
    error: &'static str,
}

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <meta name="theme-color" content="#121214"/>
                <AutoReload options=options.clone()/>
                <HydrationScripts options/>
                <leptos_meta::MetaTags/>
            </head>
            <body><App/></body>
        </html>
    }
}

pub fn router(ctx: &AppContext) -> AxumRouter<AppContext> {
    let manifest = format!("{}/Cargo.toml", env!("CARGO_MANIFEST_DIR"));
    let configuration = leptos::config::get_configuration(Some(&manifest))
        .expect("apps/web/Cargo.toml should contain valid Leptos configuration");
    let options = configuration.leptos_options;

    // Pages get the application context too, so server functions that resources call
    // during SSR can reach the database.
    let page_renderer = {
        let options = options.clone();
        let ctx = ctx.clone();
        leptos_axum::render_app_to_stream_with_context(
            move || provide_context(ctx.clone()),
            move || shell(options.clone()),
        )
    };

    let mut router = AxumRouter::new()
        .route("/vendor/three.module.min.js", get(three_module))
        .nest_service("/pkg", ServeDir::new(package_directory(&options)))
        .nest_service(
            "/fonts",
            ServeDir::new(format!("{}/public/fonts", env!("CARGO_MANIFEST_DIR"))),
        )
        .nest_service(
            "/assets",
            ServeDir::new(format!("{}/public/assets", env!("CARGO_MANIFEST_DIR"))),
        );

    for route in generate_route_list(App) {
        router = router.route(route.path(), get(page_renderer.clone()));
    }
    // Access is decided before a page renders. `route_layer` covers the page routes
    // only; the 404 fallback below is left alone.
    router = router.route_layer(axum::middleware::from_fn_with_state(
        ctx.clone(),
        super::page_guard::guard,
    ));

    // Server functions behind the account forms. Added after the page guard's
    // `route_layer`, so they are not page-guarded; each checks what it needs, and the
    // origin check in `app.rs` covers them like every other state change.
    let server_fn_ctx = ctx.clone();
    router = router.route(
        "/_fn/{*fn_name}",
        axum::routing::post(move |request: Request<Body>| {
            let ctx = server_fn_ctx.clone();
            async move {
                leptos_axum::handle_server_fns_with_context(
                    move || provide_context(ctx.clone()),
                    request,
                )
                .await
            }
        }),
    );

    let fallback_renderer = page_renderer.clone();
    router.fallback(move |request: Request<Body>| {
        let fallback_renderer = fallback_renderer.clone();
        async move {
            if is_non_page_path(request.uri().path()) {
                return (
                    StatusCode::NOT_FOUND,
                    Json(ApiNotFound { error: "not_found" }),
                )
                    .into_response();
            }
            fallback_renderer(request).await
        }
    })
}

fn package_directory(options: &LeptosOptions) -> String {
    format!("{}/{}", options.site_root, options.site_pkg_dir)
}

fn is_non_page_path(path: &str) -> bool {
    ["/api", "/_", "/pkg", "/fonts", "/assets", "/vendor"]
        .iter()
        .any(|prefix| path == *prefix || path.starts_with(&format!("{prefix}/")))
}

async fn three_module() -> impl IntoResponse {
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/javascript; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ),
        ],
        include_bytes!("../../public/vendor/three.module.bin").as_slice(),
    )
}
