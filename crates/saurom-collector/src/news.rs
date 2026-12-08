//! News collection from the GDELT DOC 2.0 API (free, no key).

use anyhow::{Context, Result};
use saurom_core::NewsItem;
use serde::Deserialize;
use std::time::Duration;

const GDELT_URL: &str = "https://api.gdeltproject.org/api/v2/doc/doc";

/// GDELT search query per sector id.
pub fn sector_query(sector: &str) -> Option<&'static str> {
    Some(match sector {
        "defense" => r#"(military OR "defense spending" OR "armed forces" OR "defence ministry")"#,
        "health" => r#"(hospital OR vaccine OR epidemic OR "public health" OR "health ministry")"#,
        "education" => r#"(university OR schools OR literacy OR "education ministry" OR students)"#,
        "agriculture" => r#"(agriculture OR crops OR farmers OR harvest OR "food security")"#,
        "automation" => {
            r#"(automation OR robotics OR "artificial intelligence" OR semiconductors)"#
        }
        _ => return None,
    })
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    articles: Vec<Article>,
}

#[derive(Deserialize)]
struct Article {
    url: String,
    title: String,
    #[serde(default)]
    seendate: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    sourcecountry: String,
}

/// "20261208T034500Z" -> "2026-12-08T03:45:00Z"
fn iso_date(d: &str) -> String {
    if d.len() == 16 && d.as_bytes()[8] == b'T' {
        format!(
            "{}-{}-{}T{}:{}:{}Z",
            &d[0..4],
            &d[4..6],
            &d[6..8],
            &d[9..11],
            &d[11..13],
            &d[13..15]
        )
    } else {
        d.to_string()
    }
}

pub fn parse_gdelt(sector: &str, body: &str) -> Result<Vec<NewsItem>> {
    let resp: Response = serde_json::from_str(body).with_context(|| {
        format!(
            "unexpected GDELT response: {}",
            body.chars().take(120).collect::<String>()
        )
    })?;
    Ok(resp
        .articles
        .into_iter()
        .filter(|a| !a.title.trim().is_empty() && a.url.starts_with("http"))
        .map(|a| NewsItem {
            url: a.url,
            sector: sector.to_string(),
            title: a.title.trim().to_string(),
            domain: a.domain,
            language: a.language,
            source_country: a.sourcecountry,
            seen_at: iso_date(&a.seendate),
            ..Default::default()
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
                .timeout(Duration::from_secs(60))
                .build()?,
        })
    }

    /// Latest articles of the last `hours` for a sector. GDELT allows one request every 5 s.
    pub async fn sector_news(&self, sector: &str, hours: u32, max: u32) -> Result<Vec<NewsItem>> {
        let query = sector_query(sector).with_context(|| format!("unknown sector {sector}"))?;
        let body = self
            .client
            .get(GDELT_URL)
            .query(&[
                ("query", query),
                ("mode", "artlist"),
                ("format", "json"),
                ("sort", "hybridrel"),
                ("maxrecords", &max.to_string()),
                ("timespan", &format!("{hours}h")),
            ])
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        parse_gdelt(sector, &body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_articles_and_dates() {
        let body = r#"{"articles":[
            {"url":"https://a.com/x","title":" Army news ","seendate":"20261208T034500Z","domain":"a.com","language":"English","sourcecountry":"Colombia"},
            {"url":"https://b.com/y","title":""}
        ]}"#;
        let n = parse_gdelt("defense", body).unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].title, "Army news");
        assert_eq!(n[0].seen_at, "2026-12-08T03:45:00Z");
        assert_eq!(n[0].sector, "defense");
    }

    #[test]
    fn rate_limit_text_is_an_error() {
        assert!(parse_gdelt("health", "Please limit requests to one every 5 seconds").is_err());
        assert!(parse_gdelt("health", "{}").unwrap().is_empty());
    }

    #[test]
    fn every_sector_has_a_query() {
        for s in saurom_core::SECTORS {
            assert!(sector_query(s.id).is_some(), "{}", s.id);
        }
    }
}
