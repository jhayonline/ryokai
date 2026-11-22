#![allow(dead_code)]

pub mod fake_github;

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
use testcontainers_modules::{postgres::Postgres, redis::Redis};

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

    /// Every `Set-Cookie` header, verbatim.
    pub fn set_cookies(&self) -> Vec<String> {
        self.headers
            .get_all("set-cookie")
            .iter()
            .map(|value| value.to_str().unwrap().to_owned())
            .collect()
    }

    /// The `Set-Cookie` header for one cookie name, if the response set it.
    pub fn set_cookie(&self, name: &str) -> Option<String> {
        self.set_cookies()
            .into_iter()
            .find(|cookie| cookie.starts_with(&format!("{name}=")))
    }

    /// The value a response gave a cookie: `Some("")` when it was cleared.
    pub fn cookie_value(&self, name: &str) -> Option<String> {
        self.set_cookie(name).map(|cookie| {
            cookie
                .split(';')
                .next()
                .unwrap()
                .split_once('=')
                .unwrap()
                .1
                .to_owned()
        })
    }
}

/// The origin browsers send for this application in tests (`server.host`).
pub const ORIGIN: &str = "http://localhost";

/// How a test request presents itself.
#[derive(Clone, Debug, Default)]
pub struct Req {
    pub cookies: Vec<(String, String)>,
    pub origin: Option<String>,
    pub forwarded_for: Option<String>,
    /// The page a browser says the request came from, as a plain form post sends it.
    pub referer: Option<String>,
    /// Sends `Accept: text/html`, as a browser navigating to a page does. Leptos only
    /// turns a redirect into a real 302 for such a request.
    pub html: bool,
}

impl Req {
    /// A same-origin browser request.
    pub fn browser() -> Self {
        Self {
            origin: Some(ORIGIN.to_owned()),
            ..Self::default()
        }
    }

    pub fn cookie(mut self, name: &str, value: &str) -> Self {
        self.cookies.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn origin(mut self, origin: &str) -> Self {
        self.origin = Some(origin.to_owned());
        self
    }

    pub fn html(mut self) -> Self {
        self.html = true;
        self
    }

    pub fn client_ip(mut self, ip: &str) -> Self {
        self.forwarded_for = Some(ip.to_owned());
        self
    }

    fn apply(&self, mut request: axum_test::TestRequest) -> axum_test::TestRequest {
        use axum::http::{HeaderName, HeaderValue};
        if !self.cookies.is_empty() {
            let header = self
                .cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("; ");
            request = request.add_header(
                HeaderName::from_static("cookie"),
                HeaderValue::from_str(&header).unwrap(),
            );
        }
        if let Some(origin) = &self.origin {
            request = request.add_header(
                HeaderName::from_static("origin"),
                HeaderValue::from_str(origin).unwrap(),
            );
        }
        if self.html {
            request = request.add_header(
                HeaderName::from_static("accept"),
                HeaderValue::from_static("text/html"),
            );
        }
        if let Some(referer) = &self.referer {
            request = request.add_header(
                HeaderName::from_static("referer"),
                HeaderValue::from_str(referer).unwrap(),
            );
        }
        if let Some(ip) = &self.forwarded_for {
            request = request.add_header(
                HeaderName::from_static("x-forwarded-for"),
                HeaderValue::from_str(ip).unwrap(),
            );
        }
        request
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
    _valkey: Option<ContainerAsync<Redis>>,
    owner: DatabaseConnection,
    app: AppContext,
    app_role_url: String,
    server: TestServer,
}

impl TestApp {
    /// Boots without Valkey: rate limits behave as during an outage.
    pub async fn boot() -> Self {
        Self::boot_inner(false).await
    }

    /// Boots with a Valkey container, so rate limits and the job queue are real.
    pub async fn boot_with_valkey() -> Self {
        Self::boot_inner(true).await
    }

    async fn boot_inner(with_valkey: bool) -> Self {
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
        let valkey = if with_valkey {
            let valkey = Redis::default()
                .with_name("valkey/valkey")
                .with_tag("8-alpine")
                .start()
                .await
                .expect("Valkey test container should start");
            let valkey_host = valkey.get_host().await.expect("Valkey host");
            let valkey_port = valkey.get_host_port_ipv4(6379).await.expect("Valkey port");
            config.queue = Some(loco_rs::config::QueueConfig::Redis(
                loco_rs::config::RedisQueueConfig {
                    uri: format!("redis://{valkey_host}:{valkey_port}"),
                    dangerously_flush: false,
                    queues: Some(vec!["default".to_owned(), "mailer".to_owned()]),
                    num_workers: 1,
                    reaper: None,
                },
            ));
            Some(valkey)
        } else {
            config.queue = None;
            None
        };
        config.workers.mode = WorkerMode::ForegroundBlocking;
        let boot = RyokaiApp::boot(StartMode::ServerOnly, &Environment::Test, config)
            .await
            .expect("test application should boot");
        let server = TestServer::new(boot.router.expect("server router should exist"))
            .expect("test server should start");
        Self {
            _postgres: postgres,
            _valkey: valkey,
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

    /// Points the running application at a GitHub App configuration, such as the
    /// fake's. The server shares this store, so the next request sees it.
    pub fn use_github(&self, config: ryokai_web_ui::backend::integrations::github::GithubConfig) {
        use ryokai_web_ui::backend::integrations::github::Github;
        self.app
            .shared_store
            .insert(std::sync::Arc::new(Github::new(Some(config))));
    }

    /// Points the running application at object storage, such as a fake one.
    pub fn use_storage(&self, storage: ryokai_web_ui::backend::integrations::storage::Storage) {
        self.app.shared_store.insert(std::sync::Arc::new(storage));
    }

    /// Posts raw bytes with the given headers, as a webhook sender does.
    pub async fn post_raw(
        &self,
        path: &str,
        body: &[u8],
        headers: &[(&str, &str)],
    ) -> TestResponse {
        use axum::http::{HeaderName, HeaderValue};
        let mut request = self.server.post(path).bytes(body.to_vec().into());
        for (name, value) in headers {
            request = request.add_header(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        respond(request.await)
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
        self.get_as(path, &Req::default()).await
    }

    pub async fn get_as(&self, path: &str, req: &Req) -> TestResponse {
        respond(req.apply(self.server.get(path)).await)
    }

    pub async fn post_json(&self, path: &str, body: serde_json::Value, req: &Req) -> TestResponse {
        respond(req.apply(self.server.post(path)).json(&body).await)
    }

    pub async fn patch_json(&self, path: &str, body: serde_json::Value, req: &Req) -> TestResponse {
        respond(req.apply(self.server.patch(path)).json(&body).await)
    }

    pub async fn delete_as(&self, path: &str, req: &Req) -> TestResponse {
        respond(req.apply(self.server.delete(path)).await)
    }

    /// Posts a form as a browser does. `html` sets `Accept: text/html`, which is what
    /// a plain form submission sends when the page's script has not loaded.
    pub async fn post_form(
        &self,
        path: &str,
        fields: &[(&str, &str)],
        req: &Req,
        html: bool,
    ) -> TestResponse {
        let mut request = req.apply(self.server.post(path)).form(&fields);
        if html {
            request = request.add_header(
                axum::http::HeaderName::from_static("accept"),
                axum::http::HeaderValue::from_static("text/html"),
            );
        }
        respond(request.await)
    }

    /// The verification and reset messages delivered so far, unwrapped from
    /// quoted-printable so links can be searched.
    pub fn delivered_mail(&self) -> Vec<String> {
        self.app
            .mailer
            .as_ref()
            .expect("the test mailer is a stub")
            .deliveries()
            .messages
            .into_iter()
            .map(|message| message.replace("=\r\n", "").replace("=3D", "="))
            .collect()
    }
}

fn respond(response: axum_test::TestResponse) -> TestResponse {
    TestResponse {
        status: response.status_code().as_u16(),
        headers: response.headers().clone(),
        body: response.text(),
    }
}
