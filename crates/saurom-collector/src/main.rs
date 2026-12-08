use anyhow::Result;
use clap::Parser;
use saurom_collector::{collect, Options, DEFAULT_COUNTRIES};
use std::time::Duration;
use tracing::info;

/// SAUROM data collector: downloads public indicators by sector into SQLite.
#[derive(Parser)]
struct Args {
    /// SQLite database path
    #[arg(long, env = "SAUROM_DB", default_value = "saurom.db")]
    db: String,
    /// Comma-separated ISO3 country codes
    #[arg(long, default_value = DEFAULT_COUNTRIES, value_delimiter = ',')]
    countries: Vec<String>,
    /// Only collect these sectors (defense, health, education, agriculture, automation)
    #[arg(long, value_delimiter = ',')]
    sectors: Vec<String>,
    #[arg(long, default_value_t = 2000)]
    from: i32,
    #[arg(long, default_value_t = 2025)]
    to: i32,
    /// Run continuously, collecting every N hours
    #[arg(long)]
    every_hours: Option<u64>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let args = Args::parse();
    let opts = Options {
        db: args.db,
        countries: args.countries,
        sectors: args.sectors,
        from: args.from,
        to: args.to,
    };
    loop {
        collect(&opts).await?;
        match args.every_hours {
            Some(h) => {
                info!("next collection in {h}h");
                tokio::time::sleep(Duration::from_secs(h * 3600)).await;
            }
            None => return Ok(()),
        }
    }
}
