//! Google Gemini client used to classify news and write sector reports.

use anyhow::{Context, Result};
use saurom_core::{Classification, NewsItem, Sector};
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_MODEL: &str = "gemini-flash-lite-latest";

pub struct Gemini {
    client: reqwest::Client,
    key: String,
    model: String,
}

impl Gemini {
    pub fn new(key: impl Into<String>, model: impl Into<String>) -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(120))
                .build()?,
            key: key.into(),
            model: model.into(),
        })
    }

    /// Sends a prompt and parses the answer as JSON, retrying when the model is busy.
    pub async fn json(&self, prompt: &str) -> Result<Value> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            match self.request(prompt).await {
                Err(Busy(e)) if attempt < 4 => {
                    tracing::warn!(attempt, "Gemini busy, retrying: {e}");
                    tokio::time::sleep(Duration::from_secs(20 * attempt)).await;
                }
                Err(Busy(e) | Fatal(e)) => return Err(e),
                Ok(v) => return Ok(v),
            }
        }
    }

    async fn request(&self, prompt: &str) -> std::result::Result<Value, Failure> {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
            self.model
        );
        let resp = self
            .client
            .post(url)
            .header("x-goog-api-key", &self.key)
            .json(&json!({
                "contents": [{"parts": [{"text": prompt}]}],
                "generationConfig": {"responseMimeType": "application/json", "temperature": 0.3}
            }))
            .send()
            .await
            .map_err(|e| Busy(e.into()))?;
        let status = resp.status();
        let body: Value = resp.json().await.map_err(|e| Busy(e.into()))?;
        if status.as_u16() == 429 || status.is_server_error() {
            return Err(Busy(anyhow::anyhow!(
                "Gemini {status}: {}",
                body["error"]["message"]
            )));
        }
        if !status.is_success() {
            return Err(Fatal(anyhow::anyhow!(
                "Gemini {status}: {}",
                body["error"]["message"]
            )));
        }
        parse_answer(&body).map_err(Fatal)
    }
}

enum Failure {
    Busy(anyhow::Error),
    Fatal(anyhow::Error),
}
use Failure::{Busy, Fatal};

fn parse_answer(body: &Value) -> Result<Value> {
    let text: String = body["candidates"][0]["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| !p["thought"].as_bool().unwrap_or(false))
        .filter_map(|p| p["text"].as_str())
        .collect();
    anyhow::ensure!(!text.trim().is_empty(), "Gemini returned no text");
    let text = text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```");
    serde_json::from_str(text).context("Gemini answer is not valid JSON")
}

pub fn classify_prompt(sector: &Sector, news: &[NewsItem]) -> String {
    let mut p = format!(
        "You are an analyst at SAUROM, a data intelligence company. Sector: {}.\n\
         For each headline below return a JSON array with one object per headline:\n\
         {{\"i\": index, \"country_iso3\": ISO 3166-1 alpha-3 code of the main country concerned or null, \
         \"relevance\": integer 1-5 (how useful it is for {} decision makers; 1 = unrelated), \
         \"es\": one-sentence summary in Spanish, \"en\": in English, \"zh\": in Simplified Chinese}}.\n\
         Each summary at most 25 words. Headlines:\n",
        sector.name.en, sector.name.en
    );
    for (i, n) in news.iter().enumerate() {
        p += &format!("{i}. [{}] {}\n", n.source_country, n.title);
    }
    p
}

pub fn parse_classification(answer: &Value, count: usize) -> Vec<(usize, Classification)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_string();
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let i = o["i"].as_u64()? as usize;
            (i < count).then(|| {
                let iso = o["country_iso3"]
                    .as_str()
                    .map(|c| c.trim().to_uppercase())
                    .filter(|c| c.len() == 3 && c.chars().all(|ch| ch.is_ascii_alphabetic()));
                (
                    i,
                    Classification {
                        country_iso3: iso,
                        relevance: o["relevance"].as_i64().unwrap_or(1).clamp(1, 5),
                        summary_es: text(&o["es"]),
                        summary_en: text(&o["en"]),
                        summary_zh: text(&o["zh"]),
                    },
                )
            })
        })
        .collect()
}

pub fn report_prompt(sector: &Sector, indicators: &str, news: &[NewsItem]) -> String {
    let mut p = format!(
        "You are a senior analyst at SAUROM, a big data intelligence company. Write the weekly \
         intelligence brief for the {} sector using ONLY the data below.\n\
         Structure (plain text, no markdown symbols, use newline characters): a short overview paragraph, \
         then three section headings, each on its own line and written in the brief's language \
         (es: 'Datos clave' / 'Noticias destacadas' / 'Oportunidades'; en: 'Key data' / 'Notable news' / 'Opportunities'; \
         zh: '关键数据' / '重要新闻' / '机会'), each followed by 2-4 lines starting with '- '. \
         About 220 words. Use correct spelling with accents. Cite countries and years from the data; do not invent numbers. \
         If there is no recent news, say so in one line under the news heading.\n\
         Return JSON {{\"es\": brief in Spanish, \"en\": brief in English, \"zh\": brief in Simplified Chinese}}.\n\n\
         INDICATORS (latest value per country):\n{indicators}\nRECENT NEWS:\n",
        sector.name.en
    );
    for n in news {
        let summary = n.summary_en.as_deref().unwrap_or(&n.title);
        p += &format!(
            "- [{}] {} (relevance {})\n",
            n.country_iso3.as_deref().unwrap_or(&n.source_country),
            summary,
            n.relevance.unwrap_or(0)
        );
    }
    p
}

/// Returns (es, en, zh) briefs.
pub fn parse_report(answer: &Value) -> Result<[String; 3]> {
    let get = |k: &str| {
        answer[k]
            .as_str()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .with_context(|| format!("report missing '{k}'"))
    };
    Ok([get("es")?, get("en")?, get("zh")?])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_answer() {
        let body = json!({"candidates":[{"content":{"parts":[
            {"text":"thinking...","thought":true},
            {"text":"```json\n{\"a\":1}\n```"}
        ]}}]});
        assert_eq!(parse_answer(&body).unwrap(), json!({"a": 1}));
        assert!(parse_answer(&json!({})).is_err());
    }

    #[test]
    fn parses_classification_and_rejects_bad_rows() {
        let a = json!([
            {"i":0,"country_iso3":"col","relevance":9,"es":"Hola","en":"Hi","zh":"你好"},
            {"i":7,"relevance":3},
            {"i":1,"country_iso3":"Colombia","relevance":2}
        ]);
        let c = parse_classification(&a, 2);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].1.country_iso3.as_deref(), Some("COL"));
        assert_eq!(c[0].1.relevance, 5);
        assert_eq!(c[1].1.country_iso3, None);
    }

    #[test]
    fn report_needs_three_languages() {
        assert!(parse_report(&json!({"es":"a","en":"b","zh":"c"})).is_ok());
        assert!(parse_report(&json!({"es":"a","en":""})).is_err());
    }

    #[test]
    fn prompts_include_inputs() {
        let s = &saurom_core::SECTORS[1];
        let n = NewsItem {
            title: "Vaccine plant opens".into(),
            source_country: "Brazil".into(),
            ..Default::default()
        };
        assert!(classify_prompt(s, std::slice::from_ref(&n))
            .contains("0. [Brazil] Vaccine plant opens"));
        assert!(report_prompt(s, "X: COL 2024 = 1", &[n]).contains("X: COL 2024 = 1"));
    }
}
