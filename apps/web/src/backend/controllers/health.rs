use loco_rs::prelude::*;
use serde::Serialize;

#[derive(Serialize)]
struct Health {
    status: &'static str,
}

async fn show() -> Result<Response> {
    format::json(Health { status: "ok" })
}

pub fn routes() -> Routes {
    Routes::new().get("/api/health", show)
}
