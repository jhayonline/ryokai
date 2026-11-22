//! An in-process stand-in for GitHub's API, so tests never call github.com.
//!
//! It serves fixed installations, repositories, branches and commits, verifies the
//! app JWT against the test key's public half, and counts what it was asked.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use axum::{
    Json, Router,
    extract::{Form, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use ryokai_web_ui::backend::integrations::github::GithubConfig;
use serde::Deserialize;
use serde_json::{Value, json};

pub const PRIVATE_KEY: &str = include_str!("github/test-app-key.pem");
pub const PUBLIC_KEY: &str = include_str!("github/test-app-key.pub.pem");
pub const APP_ID: &str = "4242";
pub const WEBHOOK_SECRET: &str = "test-webhook-secret";

/// One repository the fake serves.
#[derive(Clone, Debug)]
pub struct FakeRepository {
    pub id: u64,
    pub full_name: String,
    pub default_branch: String,
    pub private: bool,
}

impl FakeRepository {
    pub fn new(id: u64, full_name: &str) -> Self {
        Self {
            id,
            full_name: full_name.to_owned(),
            default_branch: "main".to_owned(),
            private: false,
        }
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "full_name": self.full_name,
            "default_branch": self.default_branch,
            "private": self.private,
            "pushed_at": "2026-11-20T10:00:00Z",
        })
    }
}

#[derive(Default)]
struct World {
    /// Installation id to (account login, account type, repositories).
    installations: HashMap<String, (String, String, Vec<FakeRepository>)>,
    /// OAuth code to the installation ids its user can see.
    codes: HashMap<String, Vec<String>>,
}

#[derive(Default)]
pub struct Counters {
    pub mints: AtomicUsize,
    pub requests: AtomicUsize,
}

#[derive(Clone)]
struct FakeState {
    world: Arc<Mutex<World>>,
    counters: Arc<Counters>,
    failing: Arc<AtomicBool>,
}

/// A running fake. Dropping it leaves the server running until the test ends,
/// which is harmless.
pub struct FakeGithub {
    pub url: String,
    state: FakeState,
}

impl FakeGithub {
    pub async fn start() -> Self {
        let state = FakeState {
            world: Arc::new(Mutex::new(World::default())),
            counters: Arc::new(Counters::default()),
            failing: Arc::new(AtomicBool::new(false)),
        };
        let router = Router::new()
            .route("/app", get(app))
            .route("/app/installations/{id}/access_tokens", post(mint))
            .route("/installation/repositories", get(installation_repositories))
            .route("/repositories/{id}", get(repository))
            .route("/repos/{owner}/{name}/branches", get(branches))
            .route("/repos/{owner}/{name}/commits/{branch}", get(commit))
            .route("/login/oauth/access_token", post(exchange))
            .route("/user/installations", get(user_installations))
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { url, state }
    }

    /// Configuration pointing a client at this fake, signed with the test key.
    pub fn config(&self) -> GithubConfig {
        GithubConfig {
            api_url: self.url.clone(),
            web_url: self.url.clone(),
            app_id: APP_ID.to_owned(),
            app_slug: None,
            private_key: PRIVATE_KEY.to_owned(),
            webhook_secret: WEBHOOK_SECRET.to_owned(),
            client_id: "client-id".to_owned(),
            client_secret: "client-secret".to_owned(),
        }
    }

    pub fn add_installation(&self, id: &str, login: &str, repositories: Vec<FakeRepository>) {
        self.state.world.lock().unwrap().installations.insert(
            id.to_owned(),
            (login.to_owned(), "Organization".to_owned(), repositories),
        );
    }

    /// An OAuth code whose user can see `installations`.
    pub fn add_code(&self, code: &str, installations: &[&str]) {
        self.state.world.lock().unwrap().codes.insert(
            code.to_owned(),
            installations.iter().map(|id| (*id).to_owned()).collect(),
        );
    }

    /// Every endpoint answers 500, with a body that must never reach a customer.
    pub fn fail(&self, failing: bool) {
        self.state.failing.store(failing, Ordering::SeqCst);
    }

    pub fn mints(&self) -> usize {
        self.state.counters.mints.load(Ordering::SeqCst)
    }

    pub fn requests(&self) -> usize {
        self.state.counters.requests.load(Ordering::SeqCst)
    }
}

const FAILURE_BODY: &str = "internal detail: app 4242 private key fingerprint abc";

fn failed() -> Response {
    (StatusCode::INTERNAL_SERVER_ERROR, FAILURE_BODY).into_response()
}

fn count(state: &FakeState) -> bool {
    state.counters.requests.fetch_add(1, Ordering::SeqCst);
    state.failing.load(Ordering::SeqCst)
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::to_owned)
}

/// Tokens are `ghs_<installation>_<n>`, so the fake can tell which installation asks.
fn installation_of(headers: &HeaderMap) -> Option<String> {
    let token = bearer(headers)?;
    let rest = token.strip_prefix("ghs_")?;
    Some(rest.split('_').next()?.to_owned())
}

/// The slug the fake reports for the test app.
pub const APP_SLUG: &str = "ryokai-test";

fn app_jwt_is_valid(headers: &HeaderMap) -> bool {
    let Some(jwt) = bearer(headers) else {
        return false;
    };
    let key = jsonwebtoken::DecodingKey::from_rsa_pem(PUBLIC_KEY.as_bytes()).unwrap();
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::RS256);
    validation.set_required_spec_claims(&["exp", "iat", "iss"]);
    jsonwebtoken::decode::<Value>(&jwt, &key, &validation).is_ok_and(|claims| {
        let lifetime =
            claims.claims["exp"].as_i64().unwrap() - claims.claims["iat"].as_i64().unwrap();
        claims.claims["iss"] == APP_ID && lifetime <= 600
    })
}

async fn app(State(state): State<FakeState>, headers: HeaderMap) -> Response {
    if count(&state) {
        return failed();
    }
    if !app_jwt_is_valid(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({ "id": APP_ID.parse::<u64>().unwrap(), "slug": APP_SLUG })).into_response()
}

async fn mint(
    State(state): State<FakeState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if count(&state) {
        return failed();
    }
    if !app_jwt_is_valid(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !state.world.lock().unwrap().installations.contains_key(&id) {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "Not Found" })),
        )
            .into_response();
    }
    let n = state.counters.mints.fetch_add(1, Ordering::SeqCst);
    let expires_at = chrono::Utc::now() + chrono::Duration::hours(1);
    Json(json!({ "token": format!("ghs_{id}_{n}"), "expires_at": expires_at.to_rfc3339() }))
        .into_response()
}

#[derive(Deserialize)]
struct Page {
    per_page: Option<usize>,
    page: Option<usize>,
}

async fn installation_repositories(
    State(state): State<FakeState>,
    headers: HeaderMap,
    Query(page): Query<Page>,
) -> Response {
    if count(&state) {
        return failed();
    }
    let Some(installation) = installation_of(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let world = state.world.lock().unwrap();
    let Some((_, _, repositories)) = world.installations.get(&installation) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let per_page = page.per_page.unwrap_or(30);
    let start = (page.page.unwrap_or(1) - 1) * per_page;
    let slice: Vec<Value> = repositories
        .iter()
        .skip(start)
        .take(per_page)
        .map(FakeRepository::json)
        .collect();
    Json(json!({ "total_count": repositories.len(), "repositories": slice })).into_response()
}

async fn repository(
    State(state): State<FakeState>,
    headers: HeaderMap,
    Path(id): Path<u64>,
) -> Response {
    if count(&state) {
        return failed();
    }
    let Some(installation) = installation_of(&headers) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let world = state.world.lock().unwrap();
    world
        .installations
        .get(&installation)
        .and_then(|(_, _, repositories)| repositories.iter().find(|r| r.id == id))
        .map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |found| Json(found.json()).into_response(),
        )
}

async fn branches(State(state): State<FakeState>, headers: HeaderMap) -> Response {
    if count(&state) {
        return failed();
    }
    if installation_of(&headers).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!([{ "name": "main" }, { "name": "develop" }])).into_response()
}

async fn commit(
    State(state): State<FakeState>,
    headers: HeaderMap,
    Path((_owner, _name, branch)): Path<(String, String, String)>,
) -> Response {
    if count(&state) {
        return failed();
    }
    if installation_of(&headers).is_none() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if branch == "missing" {
        // As GitHub answers it: 422, not 404.
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(
                json!({ "message": format!("No commit found for SHA: {branch}"), "status": "422" }),
            ),
        )
            .into_response();
    }
    Json(json!({
        "sha": format!("{:0>40}", branch.len()),
        "commit": { "message": format!("Head of {branch}\n\nWith a body.") },
    }))
    .into_response()
}

#[derive(Deserialize)]
struct ExchangeForm {
    client_id: String,
    client_secret: String,
    code: String,
}

async fn exchange(State(state): State<FakeState>, Form(form): Form<ExchangeForm>) -> Response {
    if count(&state) {
        return failed();
    }
    let world = state.world.lock().unwrap();
    if form.client_id != "client-id"
        || form.client_secret != "client-secret"
        || !world.codes.contains_key(&form.code)
    {
        return Json(json!({ "error": "bad_verification_code" })).into_response();
    }
    Json(json!({ "access_token": format!("ghu_{}", form.code), "token_type": "bearer" }))
        .into_response()
}

async fn user_installations(State(state): State<FakeState>, headers: HeaderMap) -> Response {
    if count(&state) {
        return failed();
    }
    let Some(code) =
        bearer(&headers).and_then(|token| token.strip_prefix("ghu_").map(str::to_owned))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let world = state.world.lock().unwrap();
    let Some(visible) = world.codes.get(&code) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let installations: Vec<Value> = visible
        .iter()
        .filter_map(|id| {
            world.installations.get(id).map(|(login, kind, _)| {
                json!({
                    "id": id.parse::<u64>().unwrap(),
                    "account": { "login": login, "type": kind },
                })
            })
        })
        .collect();
    Json(json!({ "total_count": installations.len(), "installations": installations }))
        .into_response()
}
