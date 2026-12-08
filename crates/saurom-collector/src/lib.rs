pub mod ai;
pub mod intel;
pub mod news;
pub mod sources;

use anyhow::Result;
use saurom_core::{sectors, Db, Observation, Source};
use std::collections::HashMap;
use tracing::{error, info};

pub const DEFAULT_COUNTRIES: &str = "COL,MEX,BRA,ARG,CHL,PER,ESP,USA,CHN,DEU,FRA,GBR,IND,JPN,KOR";

pub struct Options {
    pub db: String,
    pub countries: Vec<String>,
    pub sectors: Vec<String>,
    pub from: i32,
    pub to: i32,
}

impl Options {
    pub fn new(db: impl Into<String>) -> Self {
        Self {
            db: db.into(),
            countries: DEFAULT_COUNTRIES.split(',').map(String::from).collect(),
            sectors: Vec::new(),
            from: 2000,
            to: 2025,
        }
    }
}

/// Downloads every configured indicator and upserts it into the database.
/// Returns (rows stored, indicators that failed).
pub async fn collect(opts: &Options) -> Result<(usize, usize)> {
    for s in &opts.sectors {
        if sectors::find_sector(s).is_none() {
            anyhow::bail!("unknown sector '{s}'");
        }
    }
    let fetcher = sources::Fetcher::new()?;
    let mut db = Db::open(&opts.db)?;
    let countries: Vec<String> = opts
        .countries
        .iter()
        .map(|c| c.trim().to_uppercase())
        .collect();
    let mut names: HashMap<String, String> = db.countries()?.into_iter().collect();
    let (mut total, mut errors) = (0, 0);

    let mut selected: Vec<_> = sectors::all_indicators()
        .filter(|(s, _)| opts.sectors.is_empty() || opts.sectors.iter().any(|x| x == s.id))
        .collect();
    // World Bank first so WHO rows can reuse its country names.
    selected.sort_by_key(|(_, i)| i.source != Source::WorldBank);

    for (sector, ind) in selected {
        let result = match ind.source {
            Source::WorldBank => {
                fetcher
                    .world_bank(ind.code, &countries, opts.from, opts.to)
                    .await
            }
            Source::Who => fetcher.who(ind.code, &countries, opts.from, opts.to).await,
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
    Ok((total, errors))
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
