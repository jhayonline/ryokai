use std::path::{Path, PathBuf};

use loco_rs::prelude::async_trait;
use loco_rs::{
    Result,
    app::{AppContext, Hooks},
    bgworker::Queue,
    boot::{BootResult, StartMode, create_app},
    config::Config,
    controller::AppRoutes,
    environment::Environment,
    task::Tasks,
};

use std::sync::Arc;

use super::{
    auth, controllers,
    integrations::{
        github::{Github, GithubConfig},
        rate_limit::RateLimiter,
        storage::Storage,
    },
    leptos_host,
};

#[derive(Debug)]
pub struct RyokaiApp;

impl RyokaiApp {
    fn config_folder() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("config")
    }

    pub fn safe_boot_error(error: &loco_rs::Error) -> String {
        match error {
            loco_rs::Error::DB(_) => "database connection failed during application boot",
            loco_rs::Error::Redis(_) | loco_rs::Error::Worker(_) => {
                "background queue connection failed during application boot"
            }
            loco_rs::Error::WithBacktrace { inner, .. } => return Self::safe_boot_error(inner),
            _ => "application dependency failed during application boot",
        }
        .to_owned()
    }
}

#[async_trait]
impl Hooks for RyokaiApp {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    async fn load_config(environment: &Environment) -> Result<Config> {
        Config::from_folder(environment, &Self::config_folder())
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        Box::pin(create_app::<Self, ryokai_migration::Migrator>(
            mode,
            environment,
            config,
        ))
        .await
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        ctx.shared_store.insert(Arc::new(RateLimiter::from_config(
            ctx.config.queue.as_ref(),
        )));
        // Optional: without GitHub credentials the app still boots, and the pages
        // that need GitHub say it is not set up.
        ctx.shared_store
            .insert(Arc::new(Github::new(GithubConfig::from_env())));
        if let Some(storage) = Storage::from_env() {
            ctx.shared_store.insert(Arc::new(storage));
        }
        Ok(ctx)
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes()
            .add_route(controllers::health::routes())
            .add_route(controllers::auth::routes())
            .add_route(controllers::workspaces::routes())
            .add_route(controllers::github_webhook::routes())
            .add_route(controllers::payment_webhook::routes())
            .add_route(controllers::price_alerts::routes())
            .add_route(controllers::avatars::routes())
            .add_route(controllers::github::routes())
            .add_route(controllers::deployments::routes())
    }

    async fn after_routes(router: axum::Router, ctx: &AppContext) -> Result<axum::Router> {
        // The origin check wraps everything, Leptos server functions included, so
        // no state-changing route can be reached cross-site.
        Ok(router
            .merge(leptos_host::router(ctx).with_state(ctx.clone()))
            .layer(axum::middleware::from_fn_with_state(
                ctx.clone(),
                auth::origin::require_same_origin,
            )))
    }

    async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()> {
        Ok(())
    }

    fn register_tasks(_tasks: &mut Tasks) {}

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &Path) -> Result<()> {
        Ok(())
    }
}
