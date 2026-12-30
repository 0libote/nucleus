use axum::{
    Json, Router,
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    pin::Pin,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

type Snapshot = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    slug: String,
    title: String,
    groups: Vec<Group<Selection>>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Group<T> {
    name: String,
    monitors: Vec<T>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    id: String,
    label: String,
}

pub fn routes(
    snapshot: impl Fn() -> Snapshot + Clone + Send + Sync + 'static,
) -> Result<Router, String> {
    let Some(path) = std::env::var_os("NUCLEUS_STATUS_PAGES") else {
        return Ok(Router::new());
    };
    let bytes =
        std::fs::read(path).map_err(|e| format!("Cannot read NUCLEUS_STATUS_PAGES: {e}"))?;
    build(&bytes, snapshot)
}

fn build(
    bytes: &[u8],
    snapshot: impl Fn() -> Snapshot + Clone + Send + Sync + 'static,
) -> Result<Router, String> {
    let pages: Vec<Page> = serde_json::from_slice(bytes).map_err(|e| {
        format!(
            "Invalid status page at line {}, column {}",
            e.line(),
            e.column()
        )
    })?;
    let mut router = Router::new();
    let mut slugs = HashSet::new();
    for page in pages {
        if !slugs.insert(page.slug.clone()) {
            return Err("Duplicate status page slug".into());
        }
        page.validate()?;
        let root = format!("/status/{}", page.slug);
        let page = Arc::new(page);
        router = router.route(
            &format!("{root}/style.css"),
            get(async || ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], CSS)),
        );
        for suffix in ["", "/status.json", "/badge.svg"] {
            let page = page.clone();
            let snapshot = snapshot.clone();
            router = router.route(
                &format!("{root}{suffix}"),
                get(move || {
                    let page = page.clone();
                    let data = snapshot();
                    async move {
                        let Ok(data) = data.await else {
                            return StatusCode::SERVICE_UNAVAILABLE.into_response();
                        };
                        let Some(rows) = data["monitors"].as_array() else {
                            return StatusCode::SERVICE_UNAVAILABLE.into_response();
                        };
                        let report = page.report(rows);
                        match suffix {
                            "/status.json" => Json(report).into_response(),
                            "/badge.svg" => badge(report.status),
                            _ => Html(report.html(&page.slug)).into_response(),
                        }
                    }
                }),
            );
        }
    }
    Ok(router)
}

#[derive(Serialize)]
struct Report<'a> {
    title: &'a str,
    status: &'static str,
    groups: Vec<Group<Service<'a>>>,
}

#[derive(Serialize)]
struct Service<'a> {
    label: &'a str,
    status: &'static str,
    time: Option<i64>,
    uptime24: Option<f64>,
    uptime30: Option<f64>,
    history: Vec<&'static str>,
    incidents: Vec<Window>,
    maintenance: Vec<Window>,
}

#[derive(Serialize)]
struct Window {
    start: i64,
    end: Option<i64>,
}

fn windows(value: &Value, maintenance: bool) -> Vec<Window> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let start = v["start"].as_i64()?;
            let end = match v.get("end")? {
                Value::Null if !maintenance => None,
                n => Some(n.as_i64().filter(|&e| e >= start)?),
            };
            Some(Window { start, end })
        })
        .collect()
}

const STATES: [&str; 6] = ["up", "paused", "maintenance", "pending", "unknown", "down"];

fn status(sample: &Value) -> &'static str {
    state(&sample["status"])
}

fn state(value: &Value) -> &'static str {
    STATES
        .into_iter()
        .find(|&s| value == s)
        .unwrap_or("unknown")
}

fn percent(value: &Value) -> Option<f64> {
    value.as_f64().filter(|p| (0.0..=100.0).contains(p))
}

impl Page {
    fn validate(&self) -> Result<(), String> {
        if !(1..=64).contains(&self.slug.len())
            || !self
                .slug
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err("Invalid status page slug".into());
        }
        if self.title.trim().is_empty() || self.groups.is_empty() {
            return Err("Status page needs a title and at least one group".into());
        }
        let mut ids = HashSet::new();
        for group in &self.groups {
            if group.name.trim().is_empty() || group.monitors.is_empty() {
                return Err("Status group needs a name and at least one monitor".into());
            }
            for m in &group.monitors {
                if m.label.trim().is_empty()
                    || m.id.is_empty()
                    || !m
                        .id
                        .bytes()
                        .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
                    || !ids.insert(&m.id)
                {
                    return Err(
                        "Expected a public label and unique lowercase hex monitor ID per page"
                            .into(),
                    );
                }
            }
        }
        Ok(())
    }

    fn report(&self, rows: &[Value]) -> Report<'_> {
        let index: HashMap<_, _> = rows
            .iter()
            .filter_map(|r| Some((r["monitor"]["id"].as_str()?, r)))
            .collect();
        let groups: Vec<_> = self
            .groups
            .iter()
            .map(|group| Group {
                name: group.name.clone(),
                monitors: group
                    .monitors
                    .iter()
                    .map(|m| {
                        let row = index.get(m.id.as_str()).copied().unwrap_or(&Value::Null);
                        Service {
                            label: &m.label,
                            status: status(&row["current"]),
                            time: row["current"]["time"].as_i64().filter(|&t| t > 0),
                            uptime24: percent(&row["uptime24"]),
                            uptime30: percent(&row["uptime30"]),
                            history: row["history"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(state)
                                .collect(),
                            incidents: windows(&row["incidents"], false),
                            maintenance: windows(&row["monitor"]["options"]["maintenance"], true),
                        }
                    })
                    .collect(),
            })
            .collect();
        let status = groups
            .iter()
            .flat_map(|g| &g.monitors)
            .map(|m| m.status)
            .max_by_key(|s| STATES.iter().position(|v| v == s))
            .unwrap_or("unknown");
        Report {
            title: &self.title,
            status,
            groups,
        }
    }
}

fn headline(status: &str) -> &'static str {
    match status {
        "up" => "All systems operational",
        "down" => "Service disruption",
        "maintenance" => "Under maintenance",
        "paused" => "Monitoring paused",
        "pending" => "Checks pending",
        _ => "Status unknown",
    }
}

fn badge(status: &str) -> Response {
    let color = match status {
        "up" => "#11754d",
        "down" => "#b02b40",
        "maintenance" => "#3555a8",
        _ => "#555d6b",
    };
    let label = headline(status);
    ([(header::CONTENT_TYPE, "image/svg+xml")], format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="220" height="24" role="img" aria-label="Status: {label}"><title>Status: {label}</title><rect width="220" height="24" rx="4" fill="{color}"/><path fill="#293241" d="M4 0H56V24H4Q0 24 0 20V4Q0 0 4 0"/><g fill="white" font-family="sans-serif" font-size="12" text-anchor="middle"><text x="28" y="16">status</text><text x="138" y="16">{label}</text></g></svg>"##)).into_response()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn relative(time: i64, now: i64) -> String {
    let seconds = time.abs_diff(now);
    let span = match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        3600..86400 => format!("{}h {}m", seconds / 3600, seconds / 60 % 60),
        _ => format!("{}d {}h", seconds / 86400, seconds / 3600 % 24),
    };
    if time > now {
        format!("in {span}")
    } else {
        format!("{span} ago")
    }
}

impl Report<'_> {
    fn html(&self, slug: &str) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let title = escape(self.title);
        let version = crate::fingerprint(CSS.as_bytes());
        let mut out = format!(
            r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="refresh" content="60"><title>{title}</title><link rel="stylesheet" href="/status/{slug}/style.css?v={version:x}"><main><h1>{title}</h1><p class="banner {}">{}</p>"#,
            self.status,
            headline(self.status)
        );
        for g in &self.groups {
            write!(out, "<h2>{}</h2><section>", escape(&g.name)).unwrap();
            for m in &g.monitors {
                write!(
                    out,
                    r#"<article><h3>{}<span class="{}">{}</span></h3>"#,
                    escape(m.label),
                    m.status,
                    m.status
                )
                .unwrap();
                if !m.history.is_empty() {
                    let up = m.history.iter().filter(|&&s| s == "up").count();
                    write!(out, r#"<div role="img" aria-label="{up} of {} recent checks up, newest on right">"#, m.history.len()).unwrap();
                    for s in &m.history {
                        write!(out, r#"<i class="{s}" title="{s}"></i>"#).unwrap();
                    }
                    out.push_str("</div>");
                }
                let pct = |p: Option<f64>| p.map_or_else(|| "—".into(), |v| format!("{v:.2}%"));
                let last = m.time.map_or_else(
                    || "No sample".into(),
                    |t| format!("Last sample {}", relative(t, now)),
                );
                write!(
                    out,
                    "<footer><span>24h {} · 30d {}</span>{last}</footer>",
                    pct(m.uptime24),
                    pct(m.uptime30)
                )
                .unwrap();
                for (kind, list) in [("Maintenance", &m.maintenance), ("Incident", &m.incidents)] {
                    for w in list {
                        let end = w.end.map_or_else(|| "ongoing".into(), |t| relative(t, now));
                        write!(out, "<p>{kind} · {} – {end}</p>", relative(w.start, now)).unwrap();
                    }
                }
                out.push_str("</article>");
            }
            out.push_str("</section>");
        }
        write!(out, r#"<footer>Newest check on the right · Refreshes every minute <a href="/status/{slug}/status.json">JSON</a></footer></main></html>"#).unwrap();
        out
    }
}

const CSS: &str = r#"
body{margin:0;background:#f5f7fa;color:#202939;font:1rem/1.5 system-ui;overflow-wrap:anywhere}
main{max-width:48rem;margin:auto;padding:4vw 5vw}
h1{font-size:1.75rem;letter-spacing:-.03em}
h2{font-size:1.15rem;margin:2rem 0 .6rem}
section,.banner{background:white;border:1px solid #dde3ea;border-radius:1rem}
.banner{padding:1.2rem;font-size:1.3rem;font-weight:650;border-left:6px solid var(--bar)}
article{padding:1.2rem}
article+article{border-top:1px solid #dde3ea}
article p,footer{font-size:.875rem;margin:.65rem 0 0;color:#536278}
h3,footer{display:flex;justify-content:space-between;align-items:center;gap:.4rem;flex-wrap:wrap}
h3{margin:0;font-size:1rem}
h3 span{font-size:.875rem;text-transform:capitalize}
h3 span:before,.banner:before{content:"";display:inline-block;background:var(--bar);width:.65em;height:.65em;border-radius:50%;margin-right:.5em}
div{display:flex;justify-content:flex-end;gap:clamp(1px,.35vw,4px);margin:1rem 0 .5rem}
i{flex:1;max-width:.6rem;height:1.9rem;border-radius:1rem;background:var(--bar)}
.up{--bar:#1ab578}.down{--bar:#e44759}.maintenance{--bar:#5178dd}.pending{--bar:#e7a32c}.paused{--bar:#9972bd}.unknown{--bar:#a6b0bf}
main>footer{margin:1.5rem 0}a{color:inherit}
@media(prefers-color-scheme:dark){
body{background:#111622;color:#edf2fa}
section,.banner{background:#1b2332;border-color:#354055}
.banner{border-left-color:var(--bar)}
article+article{border-color:#354055}
article p,footer{color:#b8c6da}}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CONFIG: &str = r#"[
        {"slug":"one","title":"A & B","groups":[{"name":"Public","monitors":[{"id":"deadbeef","label":"<script>"}]}]},
        {"slug":"two","title":"Second","groups":[{"name":"Other","monitors":[{"id":"abc","label":"Mail"}]}]}
    ]"#;

    fn snapshot() -> Snapshot {
        Box::pin(async {
            Ok(json!({"kuma_url":"private", "monitors":[
                {"monitor":{"id":"deadbeef","name":"private","target":"private","options":{
                    "token":"private","maintenance":[{"start":2,"end":3,"note":"private"}]}},
                 "current":{"time":100,"status":"up","message":"private"},
                 "history":["down","private","up"],
                 "uptime24":99.8,"uptime30":null,
                 "incidents":[{"start":1,"end":null,"message":"private"}]},
                {"monitor":{"id":"abc"},"current":{"status":"down"}}
            ]}))
        })
    }

    async fn serve(router: Router) -> String {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = socket.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
        format!("http://{addr}/status")
    }

    #[tokio::test]
    async fn only_selected_public_fields_reach_each_page() {
        let base = serve(build(CONFIG.as_bytes(), snapshot).unwrap()).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for (path, mime) in [
            ("one", "text/html"),
            ("one/status.json", "application/json"),
            ("one/badge.svg", "image/svg+xml"),
            ("one/style.css", "text/css"),
        ] {
            let res = client.get(format!("{base}/{path}")).send().await.unwrap();
            assert_eq!(res.status(), 200);
            assert!(
                res.headers()[header::CONTENT_TYPE]
                    .to_str()
                    .unwrap()
                    .starts_with(mime)
            );
            let body = res.text().await.unwrap();
            for secret in [
                "private", "deadbeef", "Mail", "token", "message", "target", "options", "kuma_url",
            ] {
                assert!(!body.contains(secret));
            }
            match path {
                "one" => {
                    assert!(body.contains("A &amp; B") && body.contains("&lt;script&gt;"));
                    assert!(body.contains("Maintenance") && body.contains("Incident"));
                    assert!(
                        !body.contains("<script")
                            && !body.contains("<style")
                            && !body.contains("style=")
                    );
                }
                "one/status.json" => {
                    let report: Value = serde_json::from_str(&body).unwrap();
                    assert_eq!(report["status"], "up");
                    assert_eq!(
                        report["groups"][0]["monitors"][0],
                        json!({
                            "label":"<script>","time":100,"status":"up","uptime24":99.8,"uptime30":null,
                            "history":["down","unknown","up"],"incidents":[{"start":1,"end":null}],
                            "maintenance":[{"start":2,"end":3}]
                        })
                    );
                }
                "one/badge.svg" => assert!(body.contains("All systems operational")),
                _ => (),
            }
        }
        let badge = client
            .get(format!("{base}/two/badge.svg"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(badge.contains("Service disruption"));
        assert_eq!(
            client
                .get(format!("{base}/other"))
                .send()
                .await
                .unwrap()
                .status(),
            404
        );
    }

    #[tokio::test]
    async fn unavailable_snapshot_does_not_expose_errors() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for data in [Err("private".to_string()), Ok(Value::Null)] {
            let base = serve(
                build(CONFIG.as_bytes(), move || {
                    Box::pin(std::future::ready(data.clone()))
                })
                .unwrap(),
            )
            .await;
            let res = client.get(format!("{base}/one")).send().await.unwrap();
            assert_eq!(res.status(), 503);
            assert!(res.text().await.unwrap().is_empty());
        }
    }

    #[test]
    fn missing_selection_never_reports_operational() {
        let pages: Vec<Page> = serde_json::from_str(CONFIG).unwrap();
        assert_eq!(pages[0].report(&[]).status, "unknown");
    }

    #[tokio::test]
    async fn disruption_in_another_group_overrides_healthy_services() {
        let mut pages: Vec<Page> = serde_json::from_str(CONFIG).unwrap();
        let other = pages.pop().unwrap();
        pages[0].groups.extend(other.groups);
        let data = snapshot().await.unwrap();
        let report = pages[0].report(data["monitors"].as_array().unwrap());
        assert_eq!(report.status, "down");
        assert_eq!(report.groups[0].monitors[0].status, "up");
        assert_eq!(report.groups[1].monitors[0].status, "down");
    }

    #[test]
    fn rejects_ambiguous_or_unsafe_configuration() {
        for config in [
            CONFIG.replace("one", "two"),
            CONFIG.replace("one", "{slug}"),
            CONFIG.replace("one", "../admin"),
            CONFIG.replace("deadbeef", ""),
            CONFIG.replace("label", "name"),
        ] {
            assert!(build(config.as_bytes(), snapshot).is_err());
        }
    }
}
