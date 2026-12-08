//! News collection plus AI classification and sector reports.

use crate::ai::{self, Gemini};
use crate::news::NewsFetcher;
use anyhow::Result;
use saurom_core::{Db, Lang, Sector, SECTORS};
use std::collections::BTreeMap;
use std::time::Duration;
use tracing::{error, info};

/// Keeps us under the Gemini free tier per-minute limit.
const GEMINI_PAUSE: Duration = Duration::from_secs(7);

/// GKG files to read per run (15 minutes each) and articles kept per sector.
const NEWS_FILES: usize = 16;
const NEWS_PER_SECTOR: usize = 75;

/// Downloads the latest news of every sector. Returns new articles stored.
pub async fn collect_news(db_path: &str) -> Result<usize> {
    let items = NewsFetcher::new()?
        .latest_news(NEWS_FILES, NEWS_PER_SECTOR)
        .await?;
    let added = Db::open(db_path)?.insert_news(&items)?;
    for s in SECTORS {
        let n = items.iter().filter(|i| i.sector == s.id).count();
        info!(sector = s.id, found = n, "news collected");
    }
    Ok(added)
}

/// 954387000000.0 -> "954.39 billion", keeping prompts short and numbers legible.
fn readable(v: f64) -> String {
    match v.abs() {
        a if a >= 1e12 => format!("{:.2} trillion", v / 1e12),
        a if a >= 1e9 => format!("{:.2} billion", v / 1e9),
        a if a >= 1e6 => format!("{:.2} million", v / 1e6),
        _ => format!("{v:.2}"),
    }
}

/// Latest value per country of each indicator, as prompt text.
fn indicator_summary(db: &Db, sector: &Sector) -> Result<String> {
    let mut out = String::new();
    for ind in sector.indicators {
        let mut latest: BTreeMap<String, (i32, f64)> = BTreeMap::new();
        for o in db.observations(ind.code, &[])? {
            let e = latest.entry(o.country_name).or_insert((o.year, o.value));
            if o.year >= e.0 {
                *e = (o.year, o.value);
            }
        }
        if latest.is_empty() {
            continue;
        }
        let values: Vec<String> = latest
            .iter()
            .map(|(c, (y, v))| format!("{c} {y}: {}", readable(*v)))
            .collect();
        out += &format!("{} [{}]: {}\n", ind.name.en, ind.unit, values.join("; "));
    }
    Ok(out)
}

/// Classifies pending news and writes a report per sector and language.
/// Returns the Spanish reports as (sector name, body).
pub async fn analyze(db_path: &str, gemini: &Gemini) -> Result<Vec<(String, String)>> {
    let db = Db::open(db_path)?;
    let mut briefs = Vec::new();
    for s in SECTORS {
        let pending = db.unclassified_news(s.id, 40)?;
        if !pending.is_empty() {
            match gemini.json(&ai::classify_prompt(s, &pending)).await {
                Ok(answer) => {
                    let rows = ai::parse_classification(&answer, pending.len());
                    for (i, c) in &rows {
                        db.classify_news(&pending[*i].url, c)?;
                    }
                    info!(sector = s.id, classified = rows.len(), "news classified");
                }
                Err(e) => error!(sector = s.id, "classification failed: {e:#}"),
            }
            tokio::time::sleep(GEMINI_PAUSE).await;
        }

        let news: Vec<_> = db
            .top_news(s.id, 12)?
            .into_iter()
            .filter(|n| n.relevance.unwrap_or(0) >= 2)
            .collect();
        let prompt = ai::report_prompt(s, &indicator_summary(&db, s)?, &news);
        match gemini
            .json(&prompt)
            .await
            .and_then(|a| ai::parse_report(&a))
        {
            Ok(bodies) => {
                for (lang, body) in Lang::ALL.iter().zip(&bodies) {
                    db.save_report(s.id, lang.code(), body)?;
                }
                briefs.push((s.name.es.to_string(), bodies[0].clone()));
                info!(sector = s.id, "report written");
            }
            Err(e) => error!(sector = s.id, "report failed: {e:#}"),
        }
        tokio::time::sleep(GEMINI_PAUSE).await;
    }
    Ok(briefs)
}

#[cfg(test)]
mod tests {
    #[test]
    fn readable_numbers() {
        assert_eq!(super::readable(954_387_000_000.0), "954.39 billion");
        assert_eq!(super::readable(2_535_000.0), "2.54 million");
        assert_eq!(super::readable(3.2), "3.20");
    }
}
