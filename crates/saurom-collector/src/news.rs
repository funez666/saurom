//! News collection from the GDELT 2.0 Global Knowledge Graph: static files published
//! every 15 minutes (free, no key, no per-request rate limit) with the title, themes
//! and locations of articles from all over the world.

use anyhow::{Context, Result};
use saurom_core::{NewsItem, SECTORS};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::time::Duration;

const LAST_UPDATE: &str = "https://data.gdeltproject.org/gdeltv2/lastupdate.txt";
const FILES_BASE: &str = "https://data.gdeltproject.org/gdeltv2/";
/// English and machine-translated (65 languages) feeds.
const FEEDS: [&str; 2] = ["gkg", "translation.gkg"];
const MIN_SCORE: usize = 2;

/// GKG themes (substring match) and title keywords per sector id.
fn sector_signals(sector: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match sector {
        "defense" => (
            &[
                "MILITARY",
                "ARMEDCONFLICT",
                "TAX_WEAPONS",
                "CYBER_ATTACK",
                "SECURITY_SERVICES",
            ],
            &[
                "military",
                "defense",
                "defence",
                "army",
                "navy",
                "air force",
                "missile",
                "troops",
                "weapons",
            ],
        ),
        "health" => (
            &[
                "HEALTH",
                "MEDICAL",
                "DISEASE",
                "VACCINATION",
                "EPIDEMIC",
                "PANDEMIC",
            ],
            &[
                "health", "hospital", "vaccine", "disease", "outbreak", "medical", "patients",
                "doctors",
            ],
        ),
        "education" => (
            &[
                "EDUCATION",
                "SCHOOL",
                "UNIVERSITY",
                "TAX_FNCACT_STUDENT",
                "TAX_FNCACT_TEACHER",
            ],
            &[
                "school",
                "university",
                "students",
                "teachers",
                "education",
                "college",
                "literacy",
            ],
        ),
        "agriculture" => (
            &[
                "AGRICULTUR",
                "FOOD_SECURITY",
                "TAX_FNCACT_FARMER",
                "CROP",
                "TAX_FOODSTAPLES",
                "FISHERY",
                "LIVESTOCK",
            ],
            &[
                "farm",
                "agricultur",
                "crop",
                "harvest",
                "livestock",
                "food security",
                "grain",
                "fertilizer",
            ],
        ),
        "automation" => (
            &[
                "TECH_AUTOMATION",
                "SOC_EMERGINGTECH",
                "INFORMATION_AND_COMMUNICATION_TECHNOLOGIES",
                "INNOVATION_TECHNOLOGY",
            ],
            &[
                "robot",
                "automation",
                "artificial intelligence",
                " ai ",
                "semiconductor",
                "chip",
                "drone",
                "autonomous",
            ],
        ),
        _ => (&[], &[]),
    }
}

/// Best sector for an article and its score, if any reaches `MIN_SCORE`.
pub fn classify(themes: &str, title: &str) -> Option<(&'static str, usize)> {
    let title = format!(" {} ", title.to_lowercase());
    let themes: HashSet<&str> = themes.split(';').filter(|t| !t.is_empty()).collect();
    SECTORS
        .iter()
        .map(|s| {
            let (th, kw) = sector_signals(s.id);
            let t = themes
                .iter()
                .filter(|t| th.iter().any(|k| t.contains(k)))
                .count();
            let k = kw.iter().filter(|k| title.contains(*k)).count();
            (s.id, t + 3 * k)
        })
        .filter(|(_, score)| *score >= MIN_SCORE)
        .max_by_key(|(_, score)| *score)
}

/// "20261208050000" -> "2026-12-08T05:00:00Z"
fn iso_date(d: &str) -> String {
    if d.len() == 14 && d.bytes().all(|b| b.is_ascii_digit()) {
        format!(
            "{}-{}-{}T{}:{}:{}Z",
            &d[0..4],
            &d[4..6],
            &d[6..8],
            &d[8..10],
            &d[10..12],
            &d[12..14]
        )
    } else {
        d.to_string()
    }
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = s.find(open)? + open.len();
    let end = s[start..].find(close)? + start;
    Some(&s[start..end])
}

/// Most mentioned country in a GKG V1 locations field.
fn main_country(locations: &str) -> String {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for loc in locations.split(';') {
        let mut parts = loc.split('#');
        let (Some(kind), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        let country = if kind == "1" {
            name
        } else {
            name.rsplit(", ").next().unwrap_or(name)
        };
        if !country.is_empty() {
            *counts.entry(country).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(c, _)| c.to_string())
        .unwrap_or_default()
}

/// Parses a GKG CSV file into (score, article) pairs with an assigned sector.
pub fn parse_gkg(csv: &str) -> Vec<(usize, NewsItem)> {
    csv.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 27 || !f[4].starts_with("http") {
                return None;
            }
            let title = between(f[26], "<PAGE_TITLE>", "</PAGE_TITLE>")?.trim();
            if title.len() < 15 {
                return None;
            }
            let (sector, score) = classify(f[7], title)?;
            let language = between(f[25], "srclc:", ";").unwrap_or("eng").to_string();
            Some((
                score,
                NewsItem {
                    url: f[4].to_string(),
                    sector: sector.to_string(),
                    title: title.to_string(),
                    domain: f[3].to_string(),
                    language,
                    source_country: main_country(f[9]),
                    seen_at: iso_date(f[1]),
                    ..Default::default()
                },
            ))
        })
        .collect()
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The `count` GKG timestamps (15 minutes apart) ending at `latest` ("YYYYMMDDHHMMSS").
pub fn previous_stamps(latest: &str, count: usize) -> Result<Vec<String>> {
    anyhow::ensure!(latest.len() == 14, "bad GDELT timestamp {latest}");
    let n = |r: std::ops::Range<usize>| latest[r].parse::<i64>().context("bad GDELT timestamp");
    let minutes =
        (days_from_civil(n(0..4)?, n(4..6)?, n(6..8)?) * 24 + n(8..10)?) * 60 + n(10..12)?;
    Ok((0..count as i64)
        .map(|i| {
            let t = minutes - 15 * i;
            let (y, m, d) = civil_from_days(t.div_euclid(1440));
            let rem = t.rem_euclid(1440);
            format!("{y:04}{m:02}{d:02}{:02}{:02}00", rem / 60, rem % 60)
        })
        .collect())
}

pub struct NewsFetcher {
    client: reqwest::Client,
}

impl NewsFetcher {
    pub fn new() -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .user_agent("SAUROM/0.1 (+https://saurom.onrender.com)")
                .timeout(Duration::from_secs(120))
                .build()?,
        })
    }

    async fn latest_stamp(&self) -> Result<String> {
        let body = self
            .client
            .get(LAST_UPDATE)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        body.lines()
            .find(|l| l.ends_with(".gkg.csv.zip"))
            .and_then(|l| l.rsplit('/').next())
            .and_then(|f| f.split('.').next())
            .map(str::to_string)
            .context("GDELT lastupdate.txt has no GKG file")
    }

    async fn gkg_file(&self, stamp: &str, feed: &str) -> Result<String> {
        let url = format!("{FILES_BASE}{stamp}.{feed}.csv.zip");
        let bytes = self
            .client
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        let mut raw = Vec::new();
        zip.by_index(0)?.read_to_end(&mut raw)?;
        Ok(String::from_utf8_lossy(&raw).into_owned())
    }

    /// Most relevant articles per sector from the last `files` GKG updates (15 min each).
    pub async fn latest_news(&self, files: usize, per_sector: usize) -> Result<Vec<NewsItem>> {
        let stamps = previous_stamps(&self.latest_stamp().await?, files)?;
        let mut seen = HashSet::new();
        let mut by_sector: HashMap<String, Vec<(usize, NewsItem)>> = HashMap::new();
        for stamp in &stamps {
            for feed in FEEDS {
                match self.gkg_file(stamp, feed).await {
                    Ok(csv) => {
                        for (score, item) in parse_gkg(&csv) {
                            let title_key = item.title.to_lowercase();
                            if seen.insert(item.url.clone()) && seen.insert(title_key) {
                                by_sector
                                    .entry(item.sector.clone())
                                    .or_default()
                                    .push((score, item));
                            }
                        }
                    }
                    Err(e) => tracing::warn!(stamp, feed, "GKG file skipped: {e:#}"),
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
        }
        Ok(by_sector
            .into_values()
            .flat_map(|mut v| {
                v.sort_by_key(|a| std::cmp::Reverse(a.0));
                v.into_iter().take(per_sector).map(|(_, item)| item)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(url: &str, themes: &str, locations: &str, title: &str, translation: &str) -> String {
        let mut f = vec![""; 27];
        f[1] = "20261208050000";
        f[3] = "example.com";
        f[4] = url;
        f[7] = themes;
        f[9] = locations;
        f[25] = translation;
        let extras = format!("<PAGE_TITLE>{title}</PAGE_TITLE><PAGE_LINKS>x</PAGE_LINKS>");
        f[26] = &extras;
        f.join("\t")
    }

    #[test]
    fn parses_gkg_rows() {
        let csv = [
            row(
                "https://a.com/1",
                "MILITARY;ARMEDCONFLICT;",
                "1#Colombia#CO#CO#4#-72#CO;4#Bogota, Bogota, Colombia#CO#CO34#4#-74#x",
                "Army deploys troops to the border",
                "",
            ),
            row(
                "https://b.com/2",
                "TAX_ETHNICITY;",
                "",
                "Celebrity wedding photos released today",
                "",
            ),
            row(
                "https://c.com/3",
                "WB_435_AGRICULTURE_AND_FOOD_SECURITY;TAX_FNCACT_FARMERS;",
                "1#Brazil#BR#BR#0#0#BR",
                "Cosecha récord de soya en Brasil",
                "srclc:por;eng:GT",
            ),
            "too;short".to_string(),
        ]
        .join("\n");
        let items = parse_gkg(&csv);
        assert_eq!(items.len(), 2);
        let (_, army) = &items[0];
        assert_eq!(army.sector, "defense");
        assert_eq!(army.source_country, "Colombia");
        assert_eq!(army.seen_at, "2026-12-08T05:00:00Z");
        assert_eq!(army.language, "eng");
        assert_eq!(items[1].1.sector, "agriculture");
        assert_eq!(items[1].1.language, "por");
    }

    #[test]
    fn classifies_by_title_keywords() {
        assert_eq!(
            classify("", "New robot factory opens").unwrap().0,
            "automation"
        );
        assert!(classify("", "Local weather update").is_none());
    }

    #[test]
    fn steps_back_across_midnight_and_years() {
        assert_eq!(
            previous_stamps("20270101001500", 3).unwrap(),
            ["20270101001500", "20270101000000", "20261231234500"]
        );
        assert!(previous_stamps("2026", 1).is_err());
    }

    #[test]
    fn every_sector_has_signals() {
        for s in SECTORS {
            let (themes, words) = sector_signals(s.id);
            assert!(!themes.is_empty() && !words.is_empty(), "{}", s.id);
        }
    }
}
