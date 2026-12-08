use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Json, Router,
};
use minijinja::{context, Environment};
use saurom_core::{sectors, Db, Lang, SECTORS};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

struct AppState {
    db: Mutex<Db>,
    env: Environment<'static>,
    locales: HashMap<&'static str, Value>,
    config: Config,
}

pub struct Config {
    pub base_url: String,
    pub google_verification: Option<String>,
    pub contact_email: Option<String>,
    pub whatsapp: Option<String>,
    /// Resend API key; when set, contact form messages are emailed to `contact_email`.
    pub resend_api_key: Option<String>,
}

/// Keeps only the digits of a phone number, as required by https://wa.me/ links.
pub fn whatsapp_digits(phone: &str) -> Option<String> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    (digits.len() >= 8).then_some(digits)
}

type Shared = Arc<AppState>;

/// Accepts either the bare code or the whole `<meta ... content="CODE" />` tag Google shows.
pub fn verification_code(value: &str) -> String {
    let v = value.trim();
    v.split_once("content=\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map_or(v, |(code, _)| code)
        .to_string()
}

pub fn router(db: Db, config: Config) -> anyhow::Result<Router> {
    let mut env = Environment::new();
    env.add_template("base.html", include_str!("../templates/base.html"))?;
    env.add_template("home.html", include_str!("../templates/home.html"))?;
    env.add_template(
        "dashboard.html",
        include_str!("../templates/dashboard.html"),
    )?;
    env.add_template("reports.html", include_str!("../templates/reports.html"))?;
    let locales = HashMap::from([
        (
            "es",
            serde_json::from_str(include_str!("../locales/es.json"))?,
        ),
        (
            "en",
            serde_json::from_str(include_str!("../locales/en.json"))?,
        ),
        (
            "zh",
            serde_json::from_str(include_str!("../locales/zh.json"))?,
        ),
    ]);
    let state = Arc::new(AppState {
        db: Mutex::new(db),
        env,
        locales,
        config,
    });
    Ok(Router::new()
        .route("/", get(|| async { Redirect::temporary("/es") }))
        .route(
            "/healthz",
            get(|| async {
                let commit = std::env::var("RENDER_GIT_COMMIT").unwrap_or_default();
                format!("ok {}", commit.get(..7).unwrap_or(&commit))
            }),
        )
        .route(
            "/static/app.css",
            get(|| static_file("text/css", include_str!("../static/app.css"))),
        )
        .route(
            "/static/dashboard.js",
            get(|| {
                static_file(
                    "application/javascript",
                    include_str!("../static/dashboard.js"),
                )
            }),
        )
        .route(
            "/static/contact.js",
            get(|| {
                static_file(
                    "application/javascript",
                    include_str!("../static/contact.js"),
                )
            }),
        )
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .route("/api/sectors", get(api_sectors))
        .route("/api/countries", get(api_countries))
        .route("/api/observations", get(api_observations))
        .route("/api/stats", get(api_stats))
        .route("/api/contact", post(api_contact))
        .route("/{lang}", get(home))
        .route("/{lang}/dashboard", get(dashboard))
        .route("/{lang}/reports", get(reports))
        .route("/api/news", get(api_news))
        .route("/api/reports", get(api_reports))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state))
}

async fn static_file(content_type: &'static str, body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=300"),
        ],
        body,
    )
        .into_response()
}

fn internal(e: impl std::fmt::Display) -> Response {
    tracing::error!("{e:#}");
    (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response()
}

async fn robots(State(state): State<Shared>) -> String {
    format!(
        "User-agent: *\nAllow: /\nDisallow: /api/\nSitemap: {}/sitemap.xml\n",
        state.config.base_url
    )
}

async fn sitemap(State(state): State<Shared>) -> Response {
    let base = &state.config.base_url;
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">
"#,
    );
    for page in ["", "/dashboard", "/reports"] {
        for lang in Lang::ALL {
            xml += &format!("  <url>\n    <loc>{base}/{}{page}</loc>\n", lang.code());
            for alt in Lang::ALL {
                xml += &format!(
                    "    <xhtml:link rel=\"alternate\" hreflang=\"{0}\" href=\"{base}/{0}{page}\"/>\n",
                    alt.code()
                );
            }
            xml += &format!("    <xhtml:link rel=\"alternate\" hreflang=\"x-default\" href=\"{base}/es{page}\"/>\n  </url>\n");
        }
    }
    xml += "</urlset>\n";
    ([(header::CONTENT_TYPE, "application/xml")], xml).into_response()
}

#[derive(Serialize)]
struct SectorView {
    id: &'static str,
    name: &'static str,
    indicators: Vec<IndicatorView>,
}

#[derive(Serialize)]
struct IndicatorView {
    code: &'static str,
    name: &'static str,
    unit: &'static str,
    source: &'static str,
}

fn sector_views(lang: Lang) -> Vec<SectorView> {
    SECTORS
        .iter()
        .map(|s| SectorView {
            id: s.id,
            name: s.name.get(lang),
            indicators: s
                .indicators
                .iter()
                .map(|i| IndicatorView {
                    code: i.code,
                    name: i.name.get(lang),
                    unit: i.unit,
                    source: i.source.code(),
                })
                .collect(),
        })
        .collect()
}

fn render(state: &AppState, template: &str, lang: Lang, page: &str) -> Response {
    render_with(state, template, lang, page, context! {})
}

fn render_with(
    state: &AppState,
    template: &str,
    lang: Lang,
    page: &str,
    extra: minijinja::Value,
) -> Response {
    let stats = match state.db.lock().unwrap().stats() {
        Ok(s) => s,
        Err(e) => return internal(e),
    };
    let ctx = context! {
        lang => lang.code(),
        base_url => minijinja::Value::from_safe_string(state.config.base_url.clone()),
        google_verification => &state.config.google_verification,
        contact_email => &state.config.contact_email,
        whatsapp => &state.config.whatsapp,
        whatsapp_digits => state.config.whatsapp.as_deref().and_then(whatsapp_digits),
        langs => Lang::ALL.iter().map(|l| l.code()).collect::<Vec<_>>(),
        page => page,
        t => state.locales[lang.code()].clone(),
        sectors => sector_views(lang),
        stats => stats,
        ..extra
    };
    match state.env.get_template(template).and_then(|t| t.render(ctx)) {
        Ok(html) => Html(html).into_response(),
        Err(e) => internal(e),
    }
}

async fn home(State(state): State<Shared>, Path(lang): Path<String>) -> Response {
    match Lang::parse(&lang) {
        Some(l) => render(&state, "home.html", l, ""),
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn dashboard(State(state): State<Shared>, Path(lang): Path<String>) -> Response {
    match Lang::parse(&lang) {
        Some(l) => render(&state, "dashboard.html", l, "/dashboard"),
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

#[derive(Serialize)]
struct NewsView {
    url: String,
    title: String,
    domain: String,
    country: String,
    seen_at: String,
    relevance: Option<i64>,
    summary: Option<String>,
}

fn news_views(db: &Db, sector: &str, lang: Lang, limit: usize) -> anyhow::Result<Vec<NewsView>> {
    Ok(db
        .top_news(sector, limit)?
        .into_iter()
        .map(|n| NewsView {
            summary: match lang {
                Lang::Es => n.summary_es,
                Lang::En => n.summary_en,
                Lang::Zh => n.summary_zh,
            }
            .filter(|s| !s.is_empty()),
            country: n.country_iso3.unwrap_or(n.source_country),
            url: n.url,
            title: n.title,
            domain: n.domain,
            seen_at: n.seen_at,
            relevance: n.relevance,
        })
        .collect())
}

async fn reports(State(state): State<Shared>, Path(lang): Path<String>) -> Response {
    let Some(l) = Lang::parse(&lang) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let built = (|| -> anyhow::Result<_> {
        let db = state.db.lock().unwrap();
        let reports = db.reports(l.code())?;
        let mut items = Vec::new();
        for s in SECTORS {
            let r = reports.iter().find(|r| r.sector == s.id);
            items.push(context! {
                id => s.id,
                name => s.name.get(l),
                report => r.map(|r| r.body.clone()),
                updated => r.map(|r| r.created_at.clone()),
                news => news_views(&db, s.id, l, 6)?,
            });
        }
        Ok((items, db.news_count()?))
    })();
    match built {
        Ok((items, news_count)) => render_with(
            &state,
            "reports.html",
            l,
            "/reports",
            context! { reports => items, news_count => news_count },
        ),
        Err(e) => internal(e),
    }
}

#[derive(Deserialize)]
struct NewsQuery {
    sector: String,
    lang: Option<String>,
    limit: Option<usize>,
}

async fn api_news(State(state): State<Shared>, Query(q): Query<NewsQuery>) -> Response {
    if sectors::find_sector(&q.sector).is_none() {
        return (StatusCode::BAD_REQUEST, "unknown sector").into_response();
    }
    let lang = q.lang.as_deref().and_then(Lang::parse).unwrap_or(Lang::Es);
    let limit = q.limit.unwrap_or(20).min(100);
    match news_views(&state.db.lock().unwrap(), &q.sector, lang, limit) {
        Ok(n) => Json(n).into_response(),
        Err(e) => internal(e),
    }
}

async fn api_reports(State(state): State<Shared>, Query(q): Query<LangQuery>) -> Response {
    let lang = q.lang.as_deref().and_then(Lang::parse).unwrap_or(Lang::Es);
    match state.db.lock().unwrap().reports(lang.code()) {
        Ok(r) => Json(r).into_response(),
        Err(e) => internal(e),
    }
}

#[derive(Deserialize)]
struct LangQuery {
    lang: Option<String>,
}

async fn api_sectors(Query(q): Query<LangQuery>) -> Json<Vec<SectorView>> {
    let lang = q.lang.as_deref().and_then(Lang::parse).unwrap_or(Lang::Es);
    Json(sector_views(lang))
}

async fn api_countries(State(state): State<Shared>) -> Response {
    match state.db.lock().unwrap().countries() {
        Ok(c) => Json(
            c.into_iter()
                .map(|(iso3, name)| serde_json::json!({"iso3": iso3, "name": name}))
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => internal(e),
    }
}

#[derive(Deserialize)]
struct ObsQuery {
    indicator: String,
    countries: Option<String>,
}

async fn api_observations(State(state): State<Shared>, Query(q): Query<ObsQuery>) -> Response {
    if !sectors::all_indicators().any(|(_, i)| i.code == q.indicator) {
        return (StatusCode::BAD_REQUEST, "unknown indicator").into_response();
    }
    let countries: Vec<String> = q
        .countries
        .unwrap_or_default()
        .split(',')
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect();
    match state
        .db
        .lock()
        .unwrap()
        .observations(&q.indicator, &countries)
    {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => internal(e),
    }
}

async fn api_stats(State(state): State<Shared>) -> Response {
    match state.db.lock().unwrap().stats() {
        Ok(s) => Json(s).into_response(),
        Err(e) => internal(e),
    }
}

#[derive(Deserialize)]
struct ContactForm {
    name: String,
    email: String,
    sector: String,
    message: String,
    lang: String,
}

async fn api_contact(State(state): State<Shared>, Json(f): Json<ContactForm>) -> Response {
    let valid = (1..=200).contains(&f.name.trim().len())
        && f.email.contains('@')
        && f.email.len() <= 200
        && (1..=5000).contains(&f.message.trim().len())
        && sectors::find_sector(&f.sector).is_some()
        && Lang::parse(&f.lang).is_some();
    if !valid {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false})),
        )
            .into_response();
    }
    match state.db.lock().unwrap().save_contact(
        f.name.trim(),
        f.email.trim(),
        &f.sector,
        f.message.trim(),
        &f.lang,
    ) {
        Ok(()) => {
            if let (Some(key), Some(to)) =
                (&state.config.resend_api_key, &state.config.contact_email)
            {
                let (key, payload) = (key.clone(), contact_email_payload(to, &f));
                tokio::spawn(async move {
                    if let Err(e) = send_with_resend(&key, &payload).await {
                        tracing::error!("contact email not sent: {e:#}");
                    }
                });
            }
            Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(e) => internal(e),
    }
}

/// Email with the Spanish AI briefs, sent to the site owner.
pub fn reports_email_payload(
    to: &str,
    base_url: &str,
    briefs: &[(String, String)],
) -> serde_json::Value {
    let mut text = String::new();
    for (sector, body) in briefs {
        text += &format!("=== {} ===\n{body}\n\n", sector.to_uppercase());
    }
    text += &format!("Ver en la web: {base_url}/es/reports\n");
    serde_json::json!({
        "from": "SAUROM <onboarding@resend.dev>",
        "to": [to],
        "subject": "SAUROM · Informe de inteligencia por sector",
        "text": text,
    })
}

fn contact_email_payload(to: &str, f: &ContactForm) -> serde_json::Value {
    let sector = sectors::find_sector(&f.sector)
        .map(|s| s.name.es)
        .unwrap_or(&f.sector);
    serde_json::json!({
        "from": "SAUROM <onboarding@resend.dev>",
        "to": [to],
        "reply_to": f.email.trim(),
        "subject": format!("SAUROM · Nuevo mensaje de {} ({sector})", f.name.trim()),
        "text": format!(
            "Nombre: {}\nCorreo: {}\nSector: {sector}\nIdioma: {}\n\n{}",
            f.name.trim(),
            f.email.trim(),
            f.lang,
            f.message.trim()
        ),
    })
}

pub async fn send_with_resend(key: &str, payload: &serde_json::Value) -> anyhow::Result<()> {
    let resp = reqwest::Client::new()
        .post("https://api.resend.com/emails")
        .bearer_auth(key)
        .json(payload)
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!(
            "Resend {}: {}",
            resp.status(),
            resp.text().await.unwrap_or_default()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use tower::ServiceExt;

    async fn get(path: &str) -> (StatusCode, String) {
        let app = router(
            Db::open_in_memory().unwrap(),
            Config {
                base_url: "https://saurom.example".into(),
                google_verification: Some("abc123".into()),
                contact_email: Some("info@saurom.example".into()),
                whatsapp: Some("+57 300 123 4567".into()),
                resend_api_key: None,
            },
        )
        .unwrap();
        let resp = app
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let body = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn pages_render_in_all_languages() {
        for (lang, needle) in [("es", "Defensa"), ("en", "Defense"), ("zh", "国防")] {
            let (status, body) = get(&format!("/{lang}")).await;
            assert_eq!(status, StatusCode::OK);
            assert!(body.contains(needle), "{lang} home missing {needle}");
            let (status, _) = get(&format!("/{lang}/dashboard")).await;
            assert_eq!(status, StatusCode::OK);
            let (status, body) = get(&format!("/{lang}/reports")).await;
            assert_eq!(status, StatusCode::OK);
            assert!(body.contains(needle), "{lang} reports missing {needle}");
        }
        assert_eq!(get("/api/news?sector=health").await.0, StatusCode::OK);
        assert_eq!(get("/api/news?sector=x").await.0, StatusCode::BAD_REQUEST);
        assert_eq!(get("/api/reports?lang=zh").await.0, StatusCode::OK);
        assert_eq!(get("/fr").await.0, StatusCode::NOT_FOUND);
    }

    #[test]
    fn verification_code_accepts_full_tag() {
        assert_eq!(verification_code(" abc123 "), "abc123");
        let tag = r#"<meta name="google-site-verification" content="nTOn_x-9" />"#;
        assert_eq!(verification_code(tag), "nTOn_x-9");
    }

    #[tokio::test]
    async fn seo_files() {
        let (status, body) = get("/sitemap.xml").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("<loc>https://saurom.example/zh/dashboard</loc>"));
        assert!(body.contains(r#"hreflang="x-default" href="https://saurom.example/es""#));
        let (_, robots) = get("/robots.txt").await;
        assert!(robots.contains("Sitemap: https://saurom.example/sitemap.xml"));
        let (_, home) = get("/en").await;
        assert!(home.contains(r#"<link rel="canonical" href="https://saurom.example/en">"#));
        assert!(home.contains(r#"<meta name="google-site-verification" content="abc123">"#));
        assert!(home.contains("mailto:info@saurom.example"));
        assert!(home.contains("https://wa.me/573001234567"));
    }

    #[tokio::test]
    async fn api_rejects_unknown_indicator() {
        assert_eq!(
            get("/api/observations?indicator=NOPE").await.0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            get("/api/observations?indicator=SH.DYN.MORT").await.0,
            StatusCode::OK
        );
    }

    #[test]
    fn locales_have_same_keys() {
        let keys = |s: &str| {
            let v: Value = serde_json::from_str(s).unwrap();
            let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        let es = keys(include_str!("../locales/es.json"));
        assert_eq!(es, keys(include_str!("../locales/en.json")));
        assert_eq!(es, keys(include_str!("../locales/zh.json")));
    }

    #[test]
    fn contact_email_goes_to_owner_with_reply_to_sender() {
        let f = ContactForm {
            name: " Ana ".into(),
            email: "ana@example.com".into(),
            sector: "health".into(),
            message: "Hola".into(),
            lang: "es".into(),
        };
        let p = contact_email_payload("owner@example.com", &f);
        assert_eq!(p["to"][0], "owner@example.com");
        assert_eq!(p["reply_to"], "ana@example.com");
        assert_eq!(p["subject"], "SAUROM · Nuevo mensaje de Ana (Salud)");
        assert!(p["text"].as_str().unwrap().ends_with("Hola"));
    }
}
