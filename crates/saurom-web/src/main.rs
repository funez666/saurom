mod app;

use anyhow::Result;
use clap::Parser;

/// SAUROM web: multilingual site, dashboard and JSON API.
#[derive(Parser)]
struct Args {
    #[arg(long, env = "SAUROM_DB", default_value = "saurom.db")]
    db: String,
    #[arg(long, env = "SAUROM_ADDR", default_value = "0.0.0.0:8080")]
    addr: String,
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
    let router = app::router(db)?;
    let listener = tokio::net::TcpListener::bind(&args.addr).await?;
    tracing::info!("SAUROM web listening on http://{}", args.addr);
    axum::serve(listener, router).await?;
    Ok(())
}
