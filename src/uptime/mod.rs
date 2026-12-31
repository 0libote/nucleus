mod alerts;
mod checks;
mod history;
mod status;

use super::Failure;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env, fs,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Mutex, Notify, Semaphore};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub target: String,
    pub interval: u64,
    pub timeout: u64,
    pub retries: u32,
    pub paused: bool,
    pub tags: Vec<String>,
    pub options: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sample {
    pub time: i64,
    pub status: String,
    pub latency: u64,
    pub message: String,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "Randomness unavailable")?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

impl Monitor {
    fn validate(&self) -> Result<(), String> {
        if !super::label(&self.name)
            || self.target.len() > 2048
            || self.tags.len() > 32
            || !self.tags.iter().all(|t| super::label(t))
            || !self.options.is_object()
            || self.options.to_string().len() > 8192
        {
            return Err("Check the name, tags, target and options.".into());
        }
        if !(20..=86400).contains(&self.interval)
            || !(1..=60).contains(&self.timeout)
            || self.retries > 20
        {
            return Err("Use 20–86400 seconds between checks, a 1–60 second timeout and at most 20 retries.".into());
        }
        alerts::validate(self)?;
        if self.kind == "push" {
            if !self.target.is_empty() {
                return Err("Push monitors do not take a target".into());
            }
            if self.options["token"]
                .as_str()
                .is_none_or(|t| t.len() != 32 || !t.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err("Invalid push token".into());
            }
            Ok(())
        } else {
            checks::validate(self)
        }
    }
}

struct Entry {
    config: Monitor,
    current: Sample,
    failures: u32,
    down: bool,
    wake: Arc<Notify>,
    reset: Instant,
}
impl Entry {
    fn new(config: Monitor, down: bool) -> Self {
        let status = if config.paused { "paused" } else { "unknown" };
        Self {
            config,
            current: Sample {
                time: now(),
                status: status.into(),
                message: String::new(),
                latency: 0,
            },
            failures: 0,
            down,
            wake: Arc::new(Notify::new()),
            reset: Instant::now(),
        }
    }
}
struct Service {
    entries: Mutex<Vec<Entry>>,
    db: Arc<Mutex<history::History>>,
    alerts: alerts::Alerts,
    slots: Semaphore,
    client: reqwest::Client,
    kuma: Option<String>,
}
type App = Arc<Service>;
fn internal(e: String) -> Failure {
    eprintln!("Uptime: {e}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Monitoring storage unavailable".into(),
    )
}
fn bad(e: String) -> Failure {
    (StatusCode::BAD_REQUEST, e)
}
fn missing() -> Failure {
    (StatusCode::NOT_FOUND, "Unknown monitor".into())
}

struct Row {
    monitor: Value,
    current: Value,
    data: history::Summary,
}

#[derive(Serialize)]
struct Snapshot<'a> {
    channels: Vec<String>,
    kuma_url: &'a Option<String>,
    monitors: Vec<MonitorView<'a>>,
}

#[derive(Serialize)]
struct MonitorView<'a> {
    current: &'a Value,
    history: &'a serde_json::value::RawValue,
    incidents: &'a serde_json::value::RawValue,
    monitor: &'a Value,
    uptime24: Option<f64>,
    uptime30: Option<f64>,
}

impl Service {
    async fn database<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut history::History) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let mut db = self.db.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || work(&mut db))
            .await
            .map_err(|_| "Storage task failed")?
    }
    async fn snapshot(&self, id: Option<&str>) -> Result<Vec<Row>, String> {
        self.read_monitors(id, |db, m, s, time| {
            Ok(Row {
                data: db.snapshot(&m.id, time)?,
                monitor: json!(m),
                current: json!(s),
            })
        })
        .await
    }

    async fn read_monitors<T: Send + 'static>(
        &self,
        id: Option<&str>,
        project: impl Fn(&mut history::History, Monitor, Sample, i64) -> Result<T, String>
        + Send
        + 'static,
    ) -> Result<Vec<T>, String> {
        let entries = self
            .entries
            .lock()
            .await
            .iter()
            .filter(|e| id.is_none_or(|id| e.config.id == id))
            .map(|e| (e.config.clone(), e.current.clone()))
            .collect::<Vec<_>>();
        let time = now();
        self.database(move |db| {
            db.refresh()?;
            entries
                .into_iter()
                .map(|(m, mut s)| {
                    if !m.paused && alerts::maintenance(&m, time) {
                        s.status = "maintenance".into();
                    } else if !m.paused && time - s.time > (m.interval * 2 + m.timeout) as i64 {
                        s.status = "unknown".into();
                        s.message = "Check overdue".into();
                    }
                    project(db, m, s, time)
                })
                .collect()
        })
        .await
    }
    async fn record(
        &self,
        e: &mut Entry,
        result: Result<String, String>,
        latency: u64,
    ) -> Result<(), String> {
        let m = &e.config;
        let time = now();
        let (status, message) = if alerts::maintenance(m, time) {
            ("maintenance", "Scheduled maintenance".into())
        } else {
            match result {
                Ok(message) => ("up", message),
                Err(message) if !e.down && e.failures < m.retries => ("pending", message),
                Err(message) => ("down", message),
            }
        };
        let sample = Sample {
            time,
            status: status.into(),
            latency,
            message,
        };
        let id = m.id.clone();
        let row = sample.clone();
        self.database(move |db| db.record(&id, &row)).await?;
        e.failures = if status == "pending" {
            e.failures + 1
        } else {
            0
        };
        if matches!(status, "up" | "down") && (status == "down") != e.down {
            e.down = status == "down";
            self.alerts.send(m, &sample);
        }
        e.current = sample;
        Ok(())
    }
    fn schedule(self: &Arc<Self>, e: &Entry, delay: Duration) {
        if e.config.paused {
            return;
        }
        let app = self.clone();
        let m = e.config.clone();
        let wake = e.wake.clone();
        tokio::spawn(async move {
            let interval = Duration::from_secs(m.interval);
            let mut wait = if m.kind == "push" { interval } else { delay };
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {},
                    _ = wake.notified() => {},
                }
                let Ok(slot) = app.slots.acquire().await else {
                    return;
                };
                {
                    let entries = app.entries.lock().await;
                    let Some(entry) = entries.iter().find(|x| Arc::ptr_eq(&x.wake, &wake)) else {
                        return;
                    };
                    if m.kind == "push" && entry.reset.elapsed() < interval {
                        wait = interval.saturating_sub(entry.reset.elapsed());
                        continue;
                    }
                }
                let start = Instant::now();
                let result = if alerts::maintenance(&m, now()) {
                    Ok(String::new())
                } else if m.kind == "push" {
                    Err("Missed heartbeat".into())
                } else {
                    tokio::time::timeout(
                        Duration::from_secs(m.timeout),
                        checks::check(&app.client, &m),
                    )
                    .await
                    .unwrap_or_else(|_| Err("Timed out".into()))
                };
                drop(slot);
                let latency = start.elapsed().as_millis() as u64;
                let mut entries = app.entries.lock().await;
                let Some(entry) = entries.iter_mut().find(|x| Arc::ptr_eq(&x.wake, &wake)) else {
                    return;
                };
                if m.kind == "push" && entry.reset > start {
                    wait = interval;
                    continue;
                }
                if let Err(err) = app.record(entry, result, latency).await {
                    eprintln!("Uptime record failed: {err}")
                }
                wait = interval
                    .saturating_sub(start.elapsed())
                    .max(Duration::from_secs(1));
            }
        });
    }
}

const FILE: &str = "monitors.json";
fn persist(configs: Vec<&Monitor>) -> Result<(), Failure> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let data = serde_json::to_vec_pretty(&configs).unwrap();
    options
        .open("monitors.json.tmp")
        .and_then(|mut file| file.write_all(&data))
        .and_then(|_| fs::rename("monitors.json.tmp", FILE))
        .map_err(|e| internal(e.to_string()))
}
async fn save(
    State(app): State<App>,
    Json(mut m): Json<Monitor>,
) -> Result<Json<Monitor>, Failure> {
    let mut entries = app.entries.lock().await;
    let index = if m.id.is_empty() {
        if entries.len() >= 256 {
            return Err(bad("Monitor limit reached".into()));
        }
        m.id = token().map_err(internal)?;
        entries.len()
    } else {
        entries
            .iter()
            .position(|e| e.config.id == m.id)
            .ok_or_else(missing)?
    };
    let old = entries.get(index);
    if m.kind == "push" && m.options.is_object() {
        m.options["token"] = match old.filter(|e| e.config.kind == "push") {
            Some(e) => e.config.options["token"].clone(),
            None => json!(token().map_err(internal)?),
        };
    }
    m.validate().map_err(bad)?;
    if let Some(names) = m.options.get("notify") {
        let channels = app.alerts.names();
        if !names
            .as_array()
            .is_some_and(|items| items.iter().all(|v| channels.iter().any(|n| v == n)))
        {
            return Err(bad("Unknown notification channel".into()));
        }
    }
    let mut configs: Vec<_> = entries.iter().map(|e| &e.config).collect();
    if old.is_some() {
        configs[index] = &m
    } else {
        configs.push(&m)
    }
    persist(configs)?;
    let new = Entry::new(m.clone(), old.is_some_and(|e| e.down));
    if let Some(e) = old {
        e.wake.notify_one();
        entries[index] = new
    } else {
        entries.push(new)
    }
    app.schedule(&entries[index], Duration::ZERO);
    Ok(Json(m))
}
async fn remove(State(app): State<App>, Path(id): Path<String>) -> Result<StatusCode, Failure> {
    let mut entries = app.entries.lock().await;
    let index = entries
        .iter()
        .position(|e| e.config.id == id)
        .ok_or_else(missing)?;
    persist(
        entries
            .iter()
            .filter(|e| e.config.id != id)
            .map(|e| &e.config)
            .collect(),
    )?;
    entries.remove(index).wake.notify_one();
    app.database(move |db| db.remove(&id))
        .await
        .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn manual(State(app): State<App>, Path(id): Path<String>) -> Result<StatusCode, Failure> {
    let entries = app.entries.lock().await;
    let e = entries
        .iter()
        .find(|e| e.config.id == id)
        .ok_or_else(missing)?;
    if e.config.paused || e.config.kind == "push" {
        return Err(bad("Monitor cannot run on demand".into()));
    }
    e.wake.notify_one();
    Ok(StatusCode::NO_CONTENT)
}
async fn push(State(app): State<App>, Path(token): Path<String>) -> Result<StatusCode, Failure> {
    let mut entries = app.entries.lock().await;
    let e = entries
        .iter_mut()
        .find(|e| e.config.kind == "push" && !e.config.paused && e.config.options["token"] == token)
        .ok_or_else(missing)?;
    if e.current.status == "up" && e.reset.elapsed() < Duration::from_secs(1) {
        return Ok(StatusCode::NO_CONTENT);
    }
    app.record(e, Ok("Heartbeat received".into()), 0)
        .await
        .map_err(internal)?;
    e.reset = Instant::now();
    e.wake.notify_one();
    Ok(StatusCode::NO_CONTENT)
}
impl Row {
    fn view(&self) -> MonitorView<'_> {
        MonitorView {
            current: &self.current,
            history: &self.data.series.history,
            incidents: &self.data.series.incidents,
            monitor: &self.monitor,
            uptime24: self.data.uptime24,
            uptime30: self.data.uptime30,
        }
    }
}

async fn summary_response(State(app): State<App>, headers: HeaderMap) -> Result<Response, Failure> {
    let monitors = app
        .read_monitors(None, |db, m, s, time| {
            let (uptime24, statuses) = db.bars(&m.id, time)?;
            Ok(json!({
                "id": m.id, "name": m.name, "kind": m.kind,
                "target": m.target, "tags": m.tags,
                "status": s.status, "uptime24": uptime24, "statuses": statuses,
            }))
        })
        .await
        .map_err(internal)?;
    conditional(
        headers,
        json!({
            "channels": app.alerts.names(), "kuma_url": app.kuma, "monitors": monitors,
        }),
    )
}

async fn monitor_response(
    State(app): State<App>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let rows = app.snapshot(Some(&id)).await.map_err(internal)?;
    conditional(headers, rows.first().ok_or_else(missing)?.view())
}

async fn snapshot_response(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let rows = app.snapshot(None).await.map_err(internal)?;
    conditional(
        headers,
        Snapshot {
            channels: app.alerts.names(),
            kuma_url: &app.kuma,
            monitors: rows.iter().map(Row::view).collect(),
        },
    )
}

fn conditional(headers: HeaderMap, snapshot: impl Serialize) -> Result<Response, Failure> {
    let bytes = serde_json::to_vec(&snapshot).map_err(|e| internal(e.to_string()))?;
    let tag = format!("\"{:x}\"", super::fingerprint(&bytes));
    let unchanged = headers
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|s| s.split(','))
        .map(str::trim)
        .any(|value| value == "*" || value.strip_prefix("W/").unwrap_or(value) == tag);
    let response = if unchanged {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, "application/json")], bytes).into_response()
    };
    Ok(([(header::ETAG, format!("W/{tag}"))], response).into_response())
}

pub fn routes() -> Result<Router, String> {
    let mut db = history::History::open(std::path::Path::new("uptime.sqlite"))?;
    db.refresh()?;
    let configs: Vec<Monitor> = match fs::read(FILE) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(e.to_string()),
    };
    if configs.len() > 256 {
        return Err("Monitor limit reached".into());
    }
    let mut ids = std::collections::HashSet::new();
    let mut entries = vec![];
    for m in configs {
        if m.id.is_empty()
            || !m.id.bytes().all(|c| c.is_ascii_hexdigit())
            || !ids.insert(m.id.clone())
        {
            return Err("Monitor IDs must be unique hexadecimal values".into());
        }
        m.validate()?;
        let data = db.snapshot(&m.id, now())?;
        let down = data
            .series
            .outages
            .first()
            .is_some_and(|i| i["end"].is_null());
        entries.push(Entry::new(m, down));
    }
    let mut client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(0)
        .tls_info(true);
    if let Ok(proxy) = env::var("NUCLEUS_HTTP_PROXY") {
        client = client.proxy(reqwest::Proxy::all(proxy).map_err(|_| "Invalid monitor proxy")?);
    }
    let app = Arc::new(Service {
        entries: Mutex::new(entries),
        db: Arc::new(Mutex::new(db)),
        alerts: alerts::Alerts::load()?,
        slots: Semaphore::new(4),
        client: client.build().map_err(|e| e.to_string())?,
        kuma: env::var("NUCLEUS_KUMA_URL").ok(),
    });
    {
        let entries = app.entries.try_lock().unwrap();
        for (i, e) in entries.iter().enumerate() {
            app.schedule(e, Duration::from_millis(i as u64 * 125));
        }
    }
    let public = app.clone();
    let pages = status::routes(move || {
        let app = public.clone();
        Box::pin(async move {
            let rows = app.snapshot(None).await?;
            let monitors = rows
                .into_iter()
                .map(|r| {
                    json!({
                        "monitor": r.monitor, "current": r.current,
                        "uptime24": r.data.uptime24, "uptime30": r.data.uptime30,
                        "history": r.data.series.statuses,
                        "incidents": r.data.series.outages,
                    })
                })
                .collect::<Vec<_>>();
            Ok(json!({"monitors":monitors}))
        })
    })?;
    let page = axum::body::Bytes::from(super::versioned_page(
        include_str!("../../web/uptime.html"),
        &[
            ("/uptime.css", include_str!("../../web/uptime.css")),
            ("/uptime.js", include_str!("../../web/uptime.js")),
        ],
    ));
    Ok(Router::new()
        .route(
            "/uptime",
            get(move || std::future::ready(Html(page.clone()))),
        )
        .route(
            "/uptime.js",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../../web/uptime.js"),
                )
            }),
        )
        .route(
            "/uptime.css",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("../../web/uptime.css"),
                )
            }),
        )
        .route("/api/uptime", get(snapshot_response).post(save))
        .route("/api/uptime/summary", get(summary_response))
        .route("/api/uptime/{id}", get(monitor_response).delete(remove))
        .route("/api/uptime/{id}/check", post(manual))
        .route("/push/{token}", get(push).post(push))
        .with_state(app)
        .merge(pages))
}
