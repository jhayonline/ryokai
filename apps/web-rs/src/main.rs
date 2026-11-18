#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use axum::{
        Router,
        http::{HeaderValue, header},
        response::IntoResponse,
        routing::get,
    };
    use leptos::config::get_configuration;
    use leptos::prelude::*;
    use leptos_axum::{LeptosRoutes, generate_route_list};
    use ryokai_web_ui::app::App;
    use tower_http::services::ServeDir;

    fn shell(options: LeptosOptions) -> impl IntoView {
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
            include_bytes!("../public/vendor/three.module.bin").as_slice(),
        )
    }

    let conf =
        get_configuration(Some("apps/web-rs/Cargo.toml")).expect("valid Leptos configuration");
    let addr = conf.leptos_options.site_addr;
    let options = conf.leptos_options;
    let routes = generate_route_list(App);
    let app = Router::new()
        .route("/vendor/three.module.min.js", get(three_module))
        .nest_service("/fonts", ServeDir::new("apps/web-rs/public/fonts"))
        .leptos_routes(&options, routes, {
            let options = options.clone();
            move || shell(options.clone())
        })
        .fallback_service(
            leptos_axum::site_pkg_dir_service(&options)
                .fallback(leptos_axum::ErrorHandler::new(shell, options.clone())),
        )
        .with_state(options.clone());
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind preview server");
    println!("Ryokai Leptos UI listening on http://{addr}");
    axum::serve(listener, app.into_make_service())
        .await
        .expect("serve preview");
}

#[cfg(not(feature = "ssr"))]
fn main() {}
