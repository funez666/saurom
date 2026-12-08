use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Observation {
    pub source: String,
    pub indicator: String,
    pub country_iso3: String,
    pub country_name: String,
    pub year: i32,
    pub value: f64,
}

pub struct Db {
    conn: Connection,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct NewsItem {
    pub url: String,
    pub sector: String,
    pub title: String,
    pub domain: String,
    pub language: String,
    pub source_country: String,
    pub seen_at: String,
    pub country_iso3: Option<String>,
    pub relevance: Option<i64>,
    pub summary_es: Option<String>,
    pub summary_en: Option<String>,
    pub summary_zh: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Classification {
    pub country_iso3: Option<String>,
    pub relevance: i64,
    pub summary_es: String,
    pub summary_en: String,
    pub summary_zh: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub sector: String,
    pub lang: String,
    pub created_at: String,
    pub body: String,
}

#[derive(Debug, Serialize)]
pub struct Stats {
    pub observations: i64,
    pub indicators: i64,
    pub countries: i64,
    pub last_run: Option<String>,
}

impl Db {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS observations (
                source TEXT NOT NULL,
                indicator TEXT NOT NULL,
                country_iso3 TEXT NOT NULL,
                country_name TEXT NOT NULL,
                year INTEGER NOT NULL,
                value REAL NOT NULL,
                PRIMARY KEY (source, indicator, country_iso3, year)
             );
             CREATE TABLE IF NOT EXISTS collection_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                finished_at TEXT NOT NULL DEFAULT (datetime('now')),
                rows INTEGER NOT NULL,
                errors INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS contact_messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                name TEXT NOT NULL,
                email TEXT NOT NULL,
                sector TEXT NOT NULL,
                message TEXT NOT NULL,
                lang TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS news (
                url TEXT PRIMARY KEY,
                sector TEXT NOT NULL,
                title TEXT NOT NULL,
                domain TEXT NOT NULL,
                language TEXT NOT NULL,
                source_country TEXT NOT NULL,
                seen_at TEXT NOT NULL,
                country_iso3 TEXT,
                relevance INTEGER,
                summary_es TEXT,
                summary_en TEXT,
                summary_zh TEXT
             );
             CREATE TABLE IF NOT EXISTS reports (
                sector TEXT NOT NULL,
                lang TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT (datetime('now')),
                body TEXT NOT NULL,
                PRIMARY KEY (sector, lang)
             );",
        )?;
        Ok(Self { conn })
    }

    pub fn upsert_observations(&mut self, rows: &[Observation]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO observations (source, indicator, country_iso3, country_name, year, value)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(source, indicator, country_iso3, year)
                 DO UPDATE SET value = excluded.value, country_name = excluded.country_name",
            )?;
            for o in rows {
                stmt.execute(params![
                    o.source,
                    o.indicator,
                    o.country_iso3,
                    o.country_name,
                    o.year,
                    o.value
                ])?;
            }
        }
        tx.commit()?;
        Ok(rows.len())
    }

    pub fn record_run(&self, rows: usize, errors: usize) -> Result<()> {
        self.conn.execute(
            "INSERT INTO collection_runs (rows, errors) VALUES (?1, ?2)",
            params![rows as i64, errors as i64],
        )?;
        Ok(())
    }

    pub fn observations(&self, indicator: &str, countries: &[String]) -> Result<Vec<Observation>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT source, indicator, country_iso3, country_name, year, value
             FROM observations WHERE indicator = ?1 ORDER BY country_iso3, year",
        )?;
        let rows = stmt
            .query_map(params![indicator], |r| {
                Ok(Observation {
                    source: r.get(0)?,
                    indicator: r.get(1)?,
                    country_iso3: r.get(2)?,
                    country_name: r.get(3)?,
                    year: r.get(4)?,
                    value: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .filter(|o| {
                countries.is_empty()
                    || countries
                        .iter()
                        .any(|c| c.eq_ignore_ascii_case(&o.country_iso3))
            })
            .collect())
    }

    pub fn countries(&self) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT country_iso3, MAX(country_name) FROM observations GROUP BY country_iso3 ORDER BY 2",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn stats(&self) -> Result<Stats> {
        let (observations, indicators, countries) = self.conn.query_row(
            "SELECT COUNT(*), COUNT(DISTINCT indicator), COUNT(DISTINCT country_iso3) FROM observations",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let last_run =
            self.conn
                .query_row("SELECT MAX(finished_at) FROM collection_runs", [], |r| {
                    r.get(0)
                })?;
        Ok(Stats {
            observations,
            indicators,
            countries,
            last_run,
        })
    }

    pub fn save_contact(
        &self,
        name: &str,
        email: &str,
        sector: &str,
        message: &str,
        lang: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO contact_messages (name, email, sector, message, lang) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, email, sector, message, lang],
        )?;
        Ok(())
    }
}

const NEWS_COLUMNS: &str = "url, sector, title, domain, language, source_country, seen_at, country_iso3, relevance, summary_es, summary_en, summary_zh";

fn news_row(r: &rusqlite::Row) -> rusqlite::Result<NewsItem> {
    Ok(NewsItem {
        url: r.get(0)?,
        sector: r.get(1)?,
        title: r.get(2)?,
        domain: r.get(3)?,
        language: r.get(4)?,
        source_country: r.get(5)?,
        seen_at: r.get(6)?,
        country_iso3: r.get(7)?,
        relevance: r.get(8)?,
        summary_es: r.get(9)?,
        summary_en: r.get(10)?,
        summary_zh: r.get(11)?,
    })
}

impl Db {
    /// Inserts new articles, ignoring ones already stored. Returns how many were new.
    pub fn insert_news(&mut self, items: &[NewsItem]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut added = 0;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR IGNORE INTO news (url, sector, title, domain, language, source_country, seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for n in items {
                added += stmt.execute(params![
                    n.url,
                    n.sector,
                    n.title,
                    n.domain,
                    n.language,
                    n.source_country,
                    n.seen_at
                ])?;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn unclassified_news(&self, sector: &str, limit: usize) -> Result<Vec<NewsItem>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {NEWS_COLUMNS} FROM news WHERE sector = ?1 AND relevance IS NULL
             ORDER BY seen_at DESC LIMIT ?2"
        ))?;
        let rows = stmt
            .query_map(params![sector, limit as i64], news_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn classify_news(&self, url: &str, c: &Classification) -> Result<()> {
        self.conn.execute(
            "UPDATE news SET country_iso3 = ?2, relevance = ?3, summary_es = ?4, summary_en = ?5, summary_zh = ?6
             WHERE url = ?1",
            params![url, c.country_iso3, c.relevance, c.summary_es, c.summary_en, c.summary_zh],
        )?;
        Ok(())
    }

    /// Most relevant recent news of a sector (classified first).
    pub fn top_news(&self, sector: &str, limit: usize) -> Result<Vec<NewsItem>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {NEWS_COLUMNS} FROM news WHERE sector = ?1
             ORDER BY COALESCE(relevance, 0) DESC, seen_at DESC LIMIT ?2"
        ))?;
        let rows = stmt
            .query_map(params![sector, limit as i64], news_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn news_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM news", [], |r| r.get(0))?)
    }

    pub fn save_report(&self, sector: &str, lang: &str, body: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO reports (sector, lang, body) VALUES (?1, ?2, ?3)
             ON CONFLICT(sector, lang) DO UPDATE SET body = excluded.body, created_at = datetime('now')",
            params![sector, lang, body],
        )?;
        Ok(())
    }

    pub fn reports(&self, lang: &str) -> Result<Vec<Report>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT sector, lang, created_at, body FROM reports WHERE lang = ?1")?;
        let rows = stmt
            .query_map(params![lang], |r| {
                Ok(Report {
                    sector: r.get(0)?,
                    lang: r.get(1)?,
                    created_at: r.get(2)?,
                    body: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obs(country: &str, year: i32, value: f64) -> Observation {
        Observation {
            source: "world_bank".into(),
            indicator: "X".into(),
            country_iso3: country.into(),
            country_name: country.into(),
            year,
            value,
        }
    }

    #[test]
    fn upsert_replaces_and_filters() {
        let mut db = Db::open_in_memory().unwrap();
        db.upsert_observations(&[obs("COL", 2020, 1.0), obs("USA", 2020, 2.0)])
            .unwrap();
        db.upsert_observations(&[obs("COL", 2020, 5.0)]).unwrap();
        let all = db.observations("X", &[]).unwrap();
        assert_eq!(all.len(), 2);
        let col = db.observations("X", &["col".into()]).unwrap();
        assert_eq!(col, vec![obs("COL", 2020, 5.0)]);
        db.record_run(2, 0).unwrap();
        let s = db.stats().unwrap();
        assert_eq!((s.observations, s.countries), (2, 2));
        assert!(s.last_run.is_some());
    }

    #[test]
    fn news_classification_and_reports() {
        let mut db = Db::open_in_memory().unwrap();
        let item = |url: &str| NewsItem {
            url: url.into(),
            sector: "health".into(),
            title: "t".into(),
            seen_at: "2026-12-08T00:00:00Z".into(),
            ..Default::default()
        };
        assert_eq!(db.insert_news(&[item("a"), item("b")]).unwrap(), 2);
        assert_eq!(db.insert_news(&[item("a")]).unwrap(), 0);
        assert_eq!(db.unclassified_news("health", 10).unwrap().len(), 2);
        let c = Classification {
            country_iso3: Some("COL".into()),
            relevance: 5,
            summary_es: "es".into(),
            summary_en: "en".into(),
            summary_zh: "zh".into(),
        };
        db.classify_news("b", &c).unwrap();
        assert_eq!(db.unclassified_news("health", 10).unwrap().len(), 1);
        let top = db.top_news("health", 1).unwrap();
        assert_eq!((top[0].url.as_str(), top[0].relevance), ("b", Some(5)));
        db.save_report("health", "es", "v1").unwrap();
        db.save_report("health", "es", "v2").unwrap();
        let r = db.reports("es").unwrap();
        assert_eq!((r.len(), r[0].body.as_str()), (1, "v2"));
    }
}
