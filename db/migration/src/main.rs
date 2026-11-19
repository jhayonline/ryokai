use clap::Parser;
use ryokai_migration::cli::{Cli, database_url_from_env, run};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let database_url = database_url_from_env()?;
    run(cli.command, &database_url).await?;
    Ok(())
}
