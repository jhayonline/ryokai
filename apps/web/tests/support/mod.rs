#![allow(dead_code)]

use loco_rs::{
    TestServer,
    app::{AppContext, Hooks},
    boot::StartMode,
    config::WorkerMode,
    environment::Environment,
};
use ryokai_migration::Migrator;
use ryokai_web_ui::backend::app::RyokaiApp;
use sea_orm::{ConnectionTrait, Database, DatabaseConnection};
use sea_orm_migration::MigratorTrait;
use testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;

pub struct TestResponse {
    status: u16,
    body: String,
    headers: axum::http::HeaderMap,
}

impl TestResponse {
    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).expect("response body should contain JSON")
    }

    pub fn text(&self) -> &str {
        &self.body
    }

    pub fn headers(&self) -> &axum::http::HeaderMap {
        &self.headers
    }
}

pub struct BootFailure {
    pub stderr: String,
}

/// The password given to `ryokai_app` inside the throwaway test container. The
/// migrations deliberately create the role without one; production supplies it from
/// the secret store.
const APP_ROLE_PASSWORD: &str = "ryokai-app-test-password";

/// A booted application whose web process connects as `ryokai_app`, exactly as in
/// production. Booting as `postgres` would bypass row-level security and make every
/// isolation test pass without proving anything.
pub struct TestApp {
    _postgres: ContainerAsync<Postgres>,
    owner: DatabaseConnection,
    app: AppContext,
    app_role_url: String,
    server: TestServer,
}

impl TestApp {
    pub async fn boot() -> Self {
        let postgres = Postgres::default()
            .with_tag("18-alpine")
            .start()
            .await
            .expect("PostgreSQL test container should start");
        let host = postgres.get_host().await.expect("container host");
        let port = postgres
            .get_host_port_ipv4(5432)
            .await
            .expect("PostgreSQL port");

        let owner = Database::connect(format!(
            "postgres://postgres:postgres@{host}:{port}/postgres"
        ))
        .await
        .expect("owner connection should succeed");
        Migrator::up(&owner, None)
            .await
            .expect("migrations should apply as the owner");
        owner
            .execute_unprepared(&format!(
                "ALTER ROLE ryokai_app PASSWORD '{APP_ROLE_PASSWORD}'"
            ))
            .await
            .expect("owner should set the application role password");

        let mut config = RyokaiApp::load_config(&Environment::Test)
            .await
            .expect("test configuration should load");
        let app_role_url =
            format!("postgres://ryokai_app:{APP_ROLE_PASSWORD}@{host}:{port}/postgres");
        config.database.uri = app_role_url.clone();
        config.queue = None;
        config.workers.mode = WorkerMode::ForegroundBlocking;
        let boot = RyokaiApp::boot(StartMode::ServerOnly, &Environment::Test, config)
            .await
            .expect("test application should boot");
        let server = TestServer::new(boot.router.expect("server router should exist"))
            .expect("test server should start");
        Self {
            _postgres: postgres,
            owner,
            app: boot.app_context,
            app_role_url,
            server,
        }
    }

    /// The migration owner. For fixtures and assertions only; application code never
    /// receives this connection.
    pub fn owner(&self) -> &DatabaseConnection {
        &self.owner
    }

    /// The booted application's own pool, connected as `ryokai_app`.
    pub fn app_db(&self) -> &DatabaseConnection {
        &self.app.db
    }

    /// A connection string for `ryokai_app`, for tests that need their own pool shape.
    pub fn app_role_url(&self) -> &str {
        &self.app_role_url
    }

    pub fn ctx(&self) -> &AppContext {
        &self.app
    }

    /// The token signer configured for the booted application.
    pub fn jwt(&self) -> loco_rs::auth::jwt::JWT {
        let secret = &self
            .app
            .config
            .auth
            .as_ref()
            .and_then(|auth| auth.jwt.as_ref())
            .expect("test config should define a JWT secret")
            .secret;
        loco_rs::auth::jwt::JWT::new(secret)
    }

    pub async fn boot_with_database_url(database_url: &str) -> BootFailure {
        let mut config = RyokaiApp::load_config(&Environment::Test)
            .await
            .expect("test configuration should load");
        config.database.uri = database_url.to_owned();
        config.queue = None;
        config.workers.mode = WorkerMode::ForegroundBlocking;
        let error = match RyokaiApp::boot(StartMode::ServerOnly, &Environment::Test, config).await {
            Ok(_) => panic!("invalid database URL should prevent boot"),
            Err(error) => error,
        };
        BootFailure {
            stderr: RyokaiApp::safe_boot_error(&error),
        }
    }

    pub async fn get(&self, path: &str) -> TestResponse {
        let response = self.server.get(path).await;
        TestResponse {
            status: response.status_code().as_u16(),
            headers: response.headers().clone(),
            body: response.text(),
        }
    }
}
