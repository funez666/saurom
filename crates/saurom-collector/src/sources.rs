use anyhow::{bail, Context, Result};
use saurom_core::{Observation, Source};
use serde::Deserialize;
use serde_json::Value;

const WORLD_BANK_BASE: &str = "https://api.worldbank.org/v2";
const WHO_BASE: &str = "https://ghoapi.azureedge.net/api";

#[derive(Deserialize)]
struct WbMeta {
    pages: u32,
}

#[derive(Deserialize)]
struct WbRow {
    indicator: WbRef,
    country: WbRef,
    countryiso3code: String,
    date: String,
    value: Option<f64>,
}

#[derive(Deserialize)]
struct WbRef {
    id: String,
    value: String,
}

/// Parses one World Bank API page. Returns observations and the total number of pages.
pub fn parse_world_bank(body: &str) -> Result<(Vec<Observation>, u32)> {
    let v: Value = serde_json::from_str(body).context("invalid World Bank JSON")?;
    let arr = v
        .as_array()
        .context("World Bank response is not an array")?;
    if arr.len() < 2 {
        bail!(
            "World Bank error: {}",
            body.chars().take(300).collect::<String>()
        );
    }
    let meta: WbMeta = serde_json::from_value(arr[0].clone())?;
    let rows: Vec<WbRow> = serde_json::from_value(arr[1].clone()).unwrap_or_default();
    let obs = rows
        .into_iter()
        .filter_map(|r| {
            let value = r.value?;
            let year = r.date.parse().ok()?;
            let iso3 = if r.countryiso3code.is_empty() {
                r.country.id
            } else {
                r.countryiso3code
            };
            Some(Observation {
                source: Source::WorldBank.code().into(),
                indicator: r.indicator.id,
                country_iso3: iso3,
                country_name: r.country.value,
                year,
                value,
            })
        })
        .collect();
    Ok((obs, meta.pages))
}

#[derive(Deserialize)]
struct WhoResponse {
    value: Vec<WhoRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WhoRow {
    indicator_code: String,
    spatial_dim: String,
    time_dim: i32,
    numeric_value: Option<f64>,
}

pub fn parse_who(body: &str) -> Result<Vec<Observation>> {
    let resp: WhoResponse = serde_json::from_str(body).context("invalid WHO JSON")?;
    Ok(resp
        .value
        .into_iter()
        .filter_map(|r| {
            Some(Observation {
                source: Source::Who.code().into(),
                indicator: r.indicator_code,
                country_name: r.spatial_dim.clone(),
                country_iso3: r.spatial_dim,
                year: r.time_dim,
                value: r.numeric_value?,
            })
        })
        .collect())
}

pub struct Fetcher {
    client: reqwest::Client,
}

impl Fetcher {
    pub fn new() -> Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("SAUROM-collector/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(60))
            .build()?;
        Ok(Self { client })
    }

    async fn get(&self, url: &str) -> Result<String> {
        let resp = self.client.get(url).send().await?.error_for_status()?;
        Ok(resp.text().await?)
    }

    pub async fn world_bank(
        &self,
        indicator: &str,
        countries: &[String],
        from: i32,
        to: i32,
    ) -> Result<Vec<Observation>> {
        let mut out = Vec::new();
        let mut page = 1;
        loop {
            let url = format!(
                "{WORLD_BANK_BASE}/country/{}/indicator/{indicator}?format=json&per_page=1000&date={from}:{to}&page={page}",
                countries.join(";")
            );
            let (mut obs, pages) = parse_world_bank(&self.get(&url).await?)?;
            out.append(&mut obs);
            if page >= pages {
                break;
            }
            page += 1;
        }
        Ok(out)
    }

    pub async fn who(
        &self,
        indicator: &str,
        countries: &[String],
        from: i32,
        to: i32,
    ) -> Result<Vec<Observation>> {
        let spatial = countries
            .iter()
            .map(|c| format!("SpatialDim eq '{c}'"))
            .collect::<Vec<_>>()
            .join(" or ");
        let filter =
            format!("Dim1 eq 'SEX_BTSX' and TimeDim ge {from} and TimeDim le {to} and ({spatial})");
        let url = reqwest::Url::parse_with_params(
            &format!("{WHO_BASE}/{indicator}"),
            &[("$filter", filter)],
        )?;
        parse_who(&self.get(url.as_str()).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_world_bank_page() {
        let body = r#"[{"page":1,"pages":2,"per_page":2,"total":3},[
            {"indicator":{"id":"MS.MIL.XPND.GD.ZS","value":"x"},"country":{"id":"CO","value":"Colombia"},"countryiso3code":"COL","date":"2023","value":3.1,"unit":"","obs_status":"","decimal":1},
            {"indicator":{"id":"MS.MIL.XPND.GD.ZS","value":"x"},"country":{"id":"CO","value":"Colombia"},"countryiso3code":"COL","date":"2022","value":null,"unit":"","obs_status":"","decimal":1}
        ]]"#;
        let (obs, pages) = parse_world_bank(body).unwrap();
        assert_eq!(pages, 2);
        assert_eq!(obs.len(), 1);
        assert_eq!(obs[0].country_iso3, "COL");
        assert_eq!(obs[0].year, 2023);
        assert_eq!(obs[0].value, 3.1);
    }

    #[test]
    fn world_bank_error_is_reported() {
        let body = r#"[{"message":[{"id":"120","key":"Invalid value","value":"bad"}]}]"#;
        assert!(parse_world_bank(body).is_err());
    }

    #[test]
    fn parses_who() {
        let body = r#"{"value":[
            {"IndicatorCode":"WHOSIS_000001","SpatialDim":"COL","TimeDim":2021,"NumericValue":74.5,"Dim1":"SEX_BTSX"},
            {"IndicatorCode":"WHOSIS_000001","SpatialDim":"USA","TimeDim":2021,"NumericValue":null,"Dim1":"SEX_BTSX"}
        ]}"#;
        let obs = parse_who(body).unwrap();
        assert_eq!(obs.len(), 1);
        assert_eq!(obs[0].source, "who");
        assert_eq!(obs[0].value, 74.5);
    }
}
