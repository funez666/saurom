mod app;

use anyhow::Result;
use clap::Parser;
use std::time::Duration;

/// SAUROM web: multilingual site, dashboard and JSON API.
#[derive(Parser)]
struct Args {
    #[arg(long, env = "SAUROM_DB", default_value = "saurom.db")]
    db: String,
    /// Listen address (defaults to 0.0.0.0:$PORT, or 0.0.0.0:8080)
    #[arg(long, env = "SAUROM_ADDR")]
    addr: Option<String>,
    /// Public URL used in sitemap.xml and canonical links, e.g. https://saurom.com
    /// (defaults to Render's RENDER_EXTERNAL_URL, or http://localhost:8080)
    #[arg(long, env = "SAUROM_BASE_URL")]
    base_url: Option<String>,
    /// Collect data at startup and then every N hours (0 disables)
    #[arg(long, env = "SAUROM_COLLECT_EVERY_HOURS", default_value_t = 0)]
    collect_every_hours: u64,
    /// Google Search Console verification code (content of the google-site-verification meta tag)
    #[arg(long, env = "SAUROM_GOOGLE_VERIFICATION", default_value = DEFAULT_GOOGLE_VERIFICATION)]
    google_verification: String,
    /// Public contact email shown on the site
    #[arg(long, env = "SAUROM_CONTACT_EMAIL", default_value = DEFAULT_CONTACT_EMAIL)]
    contact_email: String,
    /// Public WhatsApp number with country code, e.g. "+57 300 123 4567"
    #[arg(long, env = "SAUROM_WHATSAPP", default_value = DEFAULT_WHATSAPP)]
    whatsapp: String,
    /// Resend API key used to email contact form messages
    #[arg(long, env = "RESEND_API_KEY", hide_env_values = true)]
    resend_api_key: Option<String>,
}

const DEFAULT_GOOGLE_VERIFICATION: &str = "nTOnfwReuh1dDEfjD8CyEGezH_KDrwd6S2DUm9n8U3o";
const DEFAULT_CONTACT_EMAIL: &str = "fabianalvarez666@hotmail.com";
const DEFAULT_WHATSAPP: &str = "+57 312 507 3791";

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
    let addr = args
        .addr
        .or_else(|| std::env::var("PORT").ok().map(|p| format!("0.0.0.0:{p}")))
        .unwrap_or_else(|| "0.0.0.0:8080".into());
    let base_url = args
        .base_url
        .or_else(|| std::env::var("RENDER_EXTERNAL_URL").ok())
        .unwrap_or_else(|| "http://localhost:8080".into());
    let router = app::router(
        db,
        app::Config {
            base_url: base_url.trim_end_matches('/').to_string(),
            google_verification: Some(app::verification_code(&args.google_verification))
                .filter(|v| !v.is_empty())
                .or_else(|| Some(DEFAULT_GOOGLE_VERIFICATION.to_string())),
            contact_email: Some(args.contact_email.trim().to_string()).filter(|e| e.contains('@')),
            whatsapp: Some(args.whatsapp.trim().to_string())
                .filter(|w| app::whatsapp_digits(w).is_some()),
            resend_api_key: args
                .resend_api_key
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty()),
        },
    )?;
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("SAUROM web listening on http://{addr}");
    axum::serve(listener, router).await?;
    Ok(())
}
