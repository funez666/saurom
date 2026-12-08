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
}
