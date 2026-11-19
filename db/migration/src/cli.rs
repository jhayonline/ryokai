use std::env;

use clap::{Parser, Subcommand};
use sea_orm_migration::{
    MigratorTrait,
    prelude::DbErr,
    sea_orm::{Database, DatabaseConnection},
};

use crate::Migrator;

#[derive(Debug, Parser)]
#[command(name = "ryokai-migration")]
#[command(about = "Run Ryokai's forward-only database migrations")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Clone, Copy, Debug, Subcommand)]
pub enum Command {
    /// Apply every pending migration.
    Up,
    /// Show whether each migration has been applied.
    Status,
}

pub fn database_url_from_env() -> Result<String, String> {
    ["DATABASE_URL_OWNER", "DATABASE_URL"]
        .into_iter()
        .find_map(|key| env::var(key).ok().filter(|value| !value.trim().is_empty()))
        .ok_or_else(|| "DATABASE_URL_OWNER or DATABASE_URL must be set".to_owned())
}

pub async fn apply_pending(database: &DatabaseConnection) -> Result<(), DbErr> {
    while !Migrator::get_pending_migrations(database).await?.is_empty() {
        // SeaORM wraps each `up` invocation in a PostgreSQL transaction. Applying
        // one version per invocation makes a failed successor leave every fully
        // applied predecessor and its ledger row committed.
        Migrator::up(database, Some(1)).await?;
    }
    Ok(())
}

pub async fn run(command: Command, database_url: &str) -> Result<(), DbErr> {
    let database = Database::connect(database_url).await?;

    match command {
        Command::Up => apply_pending(&database).await,
        Command::Status => {
            for migration in Migrator::get_migration_with_status(&database).await? {
                println!("{}: {}", migration.name(), migration.status());
            }
            Ok(())
        }
    }
}
