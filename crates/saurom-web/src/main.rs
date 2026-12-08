mod app;

use anyhow::Result;
use clap::Parser;
use std::time::Duration;

/// SAUROM web: multilingual site, dashboard and JSON API.
#[derive(Parser)]
struct Args {
    #[arg(long, env = "SAUROM_DB", default_value = "saurom.db")]
    db: String,
    #[arg(long, env = "SAUROM_ADDR", default_value = "0.0.0.0:8080")]
    addr: String,
    /// Public URL used in sitemap.xml and canonical links, e.g. https://saurom.com
    #[arg(long, env = "SAUROM_BASE_URL", default_value = "http://localhost:8080")]
    base_url: String,
    /// Collect data at startup and then every N hours (0 disables)
    #[arg(long, env = "SAUROM_COLLECT_EVERY_HOURS", default_value_t = 0)]
    collect_every_hours: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let args = Args::parse();
    let db = saurom_core::Db::open(&args.db)?;
    if args.collect_every_hours > 0 {
        let opts = saurom_collector::Options::new(&args.db);
        let every = Duration::from_secs(args.collect_every_hours * 3600);
        tokio::spawn(async move {
            loop {
                if let Err(e) = saurom_collector::collect(&opts).await {
                    tracing::error!("scheduled collection failed: {e:#}");
                }
                tokio::time::sleep(every).await;
            }
        });
    }
    let router = app::router(db, args.base_url.trim_end_matches('/').to_string())?;
    let listener = tokio::net::TcpListener::bind(&args.addr).await?;
    tracing::info!("SAUROM web listening on http://{}", args.addr);
    axum::serve(listener, router).await?;
    Ok(())
}
