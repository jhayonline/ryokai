use std::{env, net::SocketAddr};

use loco_rs::{
    app::Hooks,
    boot::{self, ServeParams, StartMode},
    environment::Environment,
};

use super::app::RyokaiApp;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EntryMode {
    CargoLeptosServer,
    LocoCli,
}

#[must_use]
pub const fn entry_mode(args_len: usize, leptos_site_addr_present: bool) -> EntryMode {
    if args_len == 1 && leptos_site_addr_present {
        EntryMode::CargoLeptosServer
    } else {
        EntryMode::LocoCli
    }
}

pub async fn run() -> loco_rs::Result<()> {
    match entry_mode(
        env::args_os().len(),
        env::var_os("LEPTOS_SITE_ADDR").is_some(),
    ) {
        EntryMode::LocoCli => loco_rs::cli::main::<RyokaiApp, ryokai_migration::Migrator>().await,
        EntryMode::CargoLeptosServer => run_cargo_leptos_server().await,
    }
}

async fn run_cargo_leptos_server() -> loco_rs::Result<()> {
    let environment = Environment::Development;
    let mut config = RyokaiApp::load_config(&environment).await?;
    let address = env::var("LEPTOS_SITE_ADDR")
        .map_err(|error| loco_rs::Error::Message(format!("LEPTOS_SITE_ADDR is required: {error}")))?
        .parse::<SocketAddr>()
        .map_err(|error| loco_rs::Error::Message(format!("invalid LEPTOS_SITE_ADDR: {error}")))?;
    config.server.binding = address.ip().to_string();
    config.server.port = i32::from(address.port());
    let boot = RyokaiApp::boot(StartMode::ServerOnly, &environment, config).await?;
    boot::start::<RyokaiApp>(
        boot,
        ServeParams {
            binding: address.ip().to_string(),
            port: i32::from(address.port()),
        },
        false,
    )
    .await
}
