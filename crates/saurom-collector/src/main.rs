mod sources;

use anyhow::Result;
use clap::Parser;
use saurom_core::{sectors, Db, Observation, Source};
use std::collections::HashMap;
use std::time::Duration;
use tracing::{error, info};

const DEFAULT_COUNTRIES: &str = "COL,MEX,BRA,ARG,CHL,PER,ESP,USA,CHN,DEU,FRA,GBR,IND,JPN,KOR";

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
    for s in &args.sectors {
        if sectors::find_sector(s).is_none() {
            anyhow::bail!("unknown sector '{s}'");
        }
    }
    loop {
        collect(&args).await?;
        match args.every_hours {
            Some(h) => {
                info!("next collection in {h}h");
                tokio::time::sleep(Duration::from_secs(h * 3600)).await;
            }
            None => return Ok(()),
        }
    }
}

async fn collect(args: &Args) -> Result<()> {
    let fetcher = sources::Fetcher::new()?;
    let mut db = Db::open(&args.db)?;
    let countries: Vec<String> = args
        .countries
        .iter()
        .map(|c| c.trim().to_uppercase())
        .collect();
    let mut names: HashMap<String, String> = db.countries()?.into_iter().collect();
    let (mut total, mut errors) = (0, 0);

    let mut selected: Vec<_> = sectors::all_indicators()
        .filter(|(s, _)| args.sectors.is_empty() || args.sectors.iter().any(|x| x == s.id))
        .collect();
    // World Bank first so WHO rows can reuse its country names.
    selected.sort_by_key(|(_, i)| i.source != Source::WorldBank);

    for (sector, ind) in selected {
        let result = match ind.source {
            Source::WorldBank => {
                fetcher
                    .world_bank(ind.code, &countries, args.from, args.to)
                    .await
            }
            Source::Who => fetcher.who(ind.code, &countries, args.from, args.to).await,
        };
        match result {
            Ok(mut rows) => {
                fill_names(&mut rows, &mut names);
                let n = db.upsert_observations(&rows)?;
                total += n;
                info!(
                    sector = sector.id,
                    indicator = ind.code,
                    rows = n,
                    "collected"
                );
            }
            Err(e) => {
                errors += 1;
                error!(sector = sector.id, indicator = ind.code, "failed: {e:#}");
            }
        }
    }
    db.record_run(total, errors)?;
    info!(total, errors, "collection finished");
    Ok(())
}

fn fill_names(rows: &mut [Observation], names: &mut HashMap<String, String>) {
    for r in rows.iter_mut() {
        if r.country_name != r.country_iso3 {
            names.insert(r.country_iso3.clone(), r.country_name.clone());
        } else if let Some(n) = names.get(&r.country_iso3) {
            r.country_name = n.clone();
        }
    }
}
