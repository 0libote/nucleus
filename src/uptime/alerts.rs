use super::{Monitor, Sample};
use reqwest::{Client, StatusCode, header::HeaderValue, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs, time::Duration};
use tokio::sync::mpsc;
use url::{Host, Url};

fn window(value: &Value) -> Option<(i64, i64)> {
    let start = value.get("start")?.as_i64()?;
    let end = value.get("end")?.as_i64()?;
    (start < end).then_some((start, end))
}

pub fn validate(m: &Monitor) -> Result<(), String> {
    if let Some(value) = m.options.get("maintenance") {
        let windows = value.as_array().ok_or("maintenance must be an array")?;
        if windows.iter().any(|value| window(value).is_none()) {
            return Err("Maintenance requires integer Unix seconds with start < end".into());
        }
    }
    Ok(())
}

pub fn maintenance(m: &Monitor, now: i64) -> bool {
    m.options
        .get("maintenance")
        .and_then(Value::as_array)
        .is_some_and(|windows| {
            windows
                .iter()
                .filter_map(window)
                .any(|(start, end)| start <= now && now < end)
        })
}

#[derive(Deserialize)]
struct Config {
    name: String,
    #[serde(flatten)]
    provider: Provider,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Provider {
    Webhook {
        url_env: String,
        token_env: Option<String>,
    },
    Ntfy {
        url_env: String,
        token_env: Option<String>,
    },
    Discord {
        url_env: String,
    },
    Slack {
        url_env: String,
    },
    Telegram {
        token_env: String,
        chat_id: String,
    },
    Apprise {
        url_env: String,
        token_env: Option<String>,
    },
}

struct Destination {
    provider: Provider,
    url: Url,
    authorization: Option<HeaderValue>,
}

#[derive(Serialize)]
struct Event {
    id: String,
    name: String,
    status: String,
    time: i64,
    latency: u64,
}

impl Provider {
    fn resolve(
        self,
        lookup: &impl Fn(&str) -> Option<String>,
    ) -> Result<Destination, &'static str> {
        let secret = |key: &str| {
            lookup(key)
                .filter(|s| !s.is_empty() && !s.contains(char::is_whitespace))
                .ok_or("Missing or invalid alert environment variable")
        };
        let (raw, token) = match &self {
            Self::Webhook { url_env, token_env }
            | Self::Ntfy { url_env, token_env }
            | Self::Apprise { url_env, token_env } => (secret(url_env)?, token_env.as_deref()),
            Self::Discord { url_env } | Self::Slack { url_env } => (secret(url_env)?, None),
            Self::Telegram { token_env, chat_id } => {
                let token = secret(token_env)?;
                if chat_id.trim().is_empty()
                    || !token
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b":_-".contains(&b))
                {
                    return Err("Invalid Telegram token or chat ID");
                }
                (
                    format!("https://api.telegram.org/bot{token}/sendMessage"),
                    None,
                )
            }
        };
        let url = Url::parse(&raw).map_err(|_| "Invalid alert URL")?;
        let local = match url.host() {
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            _ => false,
        };
        if !(url.scheme() == "https" || (url.scheme() == "http" && local))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err("Use HTTPS or loopback HTTP without credentials or fragments");
        }
        let authorization = if let Some(key) = token {
            let mut header = HeaderValue::from_str(&format!("Bearer {}", secret(key)?))
                .map_err(|_| "Invalid bearer token")?;
            header.set_sensitive(true);
            Some(header)
        } else {
            None
        };
        Ok(Destination {
            provider: self,
            url,
            authorization,
        })
    }
}

impl Destination {
    fn request(&self, client: &Client, event: &Event) -> reqwest::RequestBuilder {
        let mut request = client.post(self.url.clone());
        if let Some(value) = &self.authorization {
            request = request.header(reqwest::header::AUTHORIZATION, value.clone());
        }
        let down = event.status == "down";
        let state = if down { "DOWN" } else { "RECOVERED" };
        let text = format!("{state} · {} ({} ms)", event.name, event.latency);
        let payload = match &self.provider {
            Provider::Webhook { .. } => json!(event),
            Provider::Ntfy { .. } => {
                return request
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .body(text);
            }
            Provider::Discord { .. } => json!({"content":text,"allowed_mentions":{"parse":[]}}),
            Provider::Slack { .. } => json!({"text":text,"mrkdwn":false}),
            Provider::Telegram { chat_id, .. } => {
                json!({"chat_id":chat_id,"text":text,"link_preview_options":{"is_disabled":true}})
            }
            Provider::Apprise { .. } => {
                json!({"body":text,"type":if down {"failure"} else {"success"}})
            }
        };
        request
            .header("Content-Type", "application/json")
            .body(payload.to_string())
    }

    async fn deliver(&self, client: &Client, event: &Event) -> bool {
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            if let Ok(response) = self.request(client, event).send().await {
                let status = response.status();
                if status.is_success() {
                    return true;
                }
                if !status.is_server_error()
                    && !matches!(
                        status,
                        StatusCode::TOO_MANY_REQUESTS | StatusCode::REQUEST_TIMEOUT
                    )
                {
                    return false;
                }
            }
        }
        false
    }
}

#[derive(Clone, Default)]
pub struct Alerts {
    channels: BTreeMap<String, mpsc::Sender<Event>>,
}

impl Alerts {
    pub fn load() -> Result<Self, String> {
        let Some(path) = env::var_os("NUCLEUS_ALERTS") else {
            return Ok(Self::default());
        };
        let input = fs::read(path).map_err(|e| format!("Cannot read NUCLEUS_ALERTS: {e}"))?;
        Self::parse(&input, |key| env::var(key).ok())
    }

    fn parse(input: &[u8], lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let configs: Vec<Config> = serde_json::from_slice(input)
            .map_err(|e| format!("Invalid alert at line {}, column {}", e.line(), e.column()))?;
        if configs.len() > 32 {
            return Err("At most 32 alert channels are supported".into());
        }
        let mut destinations = BTreeMap::new();
        for (index, Config { name, provider }) in configs.into_iter().enumerate() {
            if name.is_empty()
                || name.trim() != name
                || name.contains(char::is_control)
                || destinations.contains_key(&name)
            {
                return Err(format!(
                    "Invalid or duplicate alert name at entry {}",
                    index + 1
                ));
            }
            let destination = provider
                .resolve(&lookup)
                .map_err(|e| format!("Alert {}: {e}", index + 1))?;
            destinations.insert(name, destination);
        }
        let client = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| "Cannot initialize alert client")?;
        let mut alerts = Self::default();
        for (name, destination) in destinations {
            let (tx, mut rx) = mpsc::channel(64);
            alerts.channels.insert(name.clone(), tx);
            let client = client.clone();
            tokio::spawn(async move {
                while let Some(event) = rx.recv().await {
                    if !destination.deliver(&client, &event).await {
                        eprintln!("Alert delivery failed for channel {name}");
                    }
                }
            });
        }
        Ok(alerts)
    }

    pub fn names(&self) -> Vec<String> {
        self.channels.keys().cloned().collect()
    }

    pub fn send(&self, m: &Monitor, s: &Sample) {
        let Some(names) = m.options.get("notify").and_then(Value::as_array) else {
            return;
        };
        if !matches!(s.status.as_str(), "up" | "down") {
            return;
        }
        for (name, tx) in &self.channels {
            if names.iter().any(|v| v.as_str() == Some(name)) {
                let event = Event {
                    id: m.id.clone(),
                    name: m.name.chars().take(400).collect(),
                    status: s.status.clone(),
                    time: s.time,
                    latency: s.latency,
                };
                if tx.try_send(event).is_err() {
                    eprintln!("Dropped alert for channel {name}: queue full or closed");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(options: Value) -> Monitor {
        Monitor {
            id: "abc".into(),
            name: "Router".into(),
            kind: "http".into(),
            target: "private".into(),
            interval: 60,
            timeout: 5,
            retries: 0,
            paused: false,
            tags: vec![],
            options,
        }
    }

    #[test]
    fn maintenance_is_half_open_and_handles_overlap() {
        let m = monitor(json!({"maintenance":[{"start":10,"end":20},{"start":15,"end":30}]}));
        validate(&m).unwrap();
        assert!(!maintenance(&m, 9));
        assert!(maintenance(&m, 10));
        assert!(maintenance(&m, 20));
        assert!(!maintenance(&m, 30));
        for options in [json!({}), json!({"maintenance":[]})] {
            let m = monitor(options);
            validate(&m).unwrap();
            assert!(!maintenance(&m, 0));
        }
        for bad in [
            json!(null),
            json!({}),
            json!([{}]),
            json!([{"start":2,"end":2}]),
            json!([{"start":3,"end":2}]),
            json!([{"start":"1","end":2}]),
        ] {
            assert!(validate(&monitor(json!({"maintenance":bad}))).is_err());
        }
    }

    #[test]
    fn rejects_invalid_channels_without_echoing_secrets() {
        let entry = json!({"name":"ops","kind":"webhook","url_env":"URL"});
        for bad in [
            json!([entry, entry]),
            json!([{"name":"ops","kind":"secret"}]),
            json!([{"name":"ops","kind":"webhook","url_env":"URL","secret":"value"}]),
        ] {
            let err = Alerts::parse(bad.to_string().as_bytes(), |_| {
                Some("https://example.org/secret".into())
            })
            .err()
            .unwrap();
            assert!(!err.contains("secret"));
        }
        for value in [
            None,
            Some("http://example.org/secret"),
            Some("https://user:secret@example.org"),
        ] {
            let err = Alerts::parse(json!([entry]).to_string().as_bytes(), |_| {
                value.map(str::to_owned)
            })
            .err()
            .unwrap();
            assert!(!err.contains("secret"));
        }
    }

    #[test]
    fn builds_provider_payloads_without_sending() {
        let client = Client::new();
        let event = Event {
            id: "abc".into(),
            name: "Router".into(),
            status: "up".into(),
            time: 10,
            latency: 12,
        };
        let text = "RECOVERED · Router (12 ms)";
        for (kind, expected) in [
            (
                "discord",
                json!({"content":text,"allowed_mentions":{"parse":[]}}),
            ),
            ("slack", json!({"text":text,"mrkdwn":false})),
            (
                "telegram",
                json!({"chat_id":"-123","text":text,"link_preview_options":{"is_disabled":true}}),
            ),
            ("apprise", json!({"body":text,"type":"success"})),
            ("ntfy", Value::Null),
        ] {
            let config = if kind == "telegram" {
                json!({"kind":kind,"token_env":"TOKEN","chat_id":"-123"})
            } else {
                json!({"kind":kind,"url_env":"URL"})
            };
            let provider: Provider = serde_json::from_value(config).unwrap();
            let dest = provider
                .resolve(&|key| {
                    Some(
                        if key == "TOKEN" {
                            "123:abc"
                        } else {
                            "https://example.org/test"
                        }
                        .into(),
                    )
                })
                .unwrap();
            let request = dest.request(&client, &event).build().unwrap();
            if kind == "telegram" {
                assert_eq!(
                    request.url().as_str(),
                    "https://api.telegram.org/bot123:abc/sendMessage"
                );
            }
            let body = request.body().unwrap().as_bytes().unwrap();
            if kind == "ntfy" {
                assert_eq!(body, text.as_bytes());
            } else {
                assert_eq!(serde_json::from_slice::<Value>(body).unwrap(), expected);
            }
        }
    }

    #[test]
    fn full_queue_drops_newest_without_blocking_other_channels() {
        let (busy, mut first) = mpsc::channel(1);
        let (free, mut second) = mpsc::channel(2);
        let alerts = Alerts {
            channels: BTreeMap::from([("busy".into(), busy), ("free".into(), free)]),
        };
        let m = monitor(json!({"notify":["busy","free"]}));
        for status in ["pending", "down", "up"] {
            alerts.send(
                &m,
                &Sample {
                    time: 10,
                    status: status.into(),
                    latency: 12,
                    message: String::new(),
                },
            );
        }
        assert_eq!(first.try_recv().unwrap().status, "down");
        assert!(first.try_recv().is_err());
        assert_eq!(second.try_recv().unwrap().status, "down");
        assert_eq!(second.try_recv().unwrap().status, "up");
    }

    #[tokio::test]
    async fn webhook_retries_in_order_and_deduplicates_channels() {
        use axum::{Json, Router, http::HeaderMap, routing::post};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/hook", listener.local_addr().unwrap());
        let (tx, mut rx) = mpsc::channel(8);
        let app = Router::new().route(
            "/hook",
            post(move |headers: HeaderMap, Json(event): Json<Value>| {
                let tx = tx.clone();
                async move {
                    let status = if event["status"] == "down" {
                        StatusCode::SERVICE_UNAVAILABLE
                    } else {
                        StatusCode::NO_CONTENT
                    };
                    tx.send((headers, event)).await.unwrap();
                    status
                }
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let alerts = Alerts::parse(
            br#"[{"name":"ops","kind":"webhook","url_env":"URL","token_env":"AUTH"}]"#,
            |key| {
                Some(if key == "URL" {
                    url.clone()
                } else {
                    "test".into()
                })
            },
        )
        .unwrap();
        assert_eq!(alerts.names(), ["ops"]);
        let mut sample = Sample {
            time: 10,
            status: "down".into(),
            latency: 12,
            message: "private".into(),
        };
        let m = monitor(json!({"notify":["ops","ops"],"token":"private"}));
        alerts.send(&monitor(json!({"notify":["unknown"]})), &sample);
        alerts.send(&m, &sample);
        sample.status = "up".into();
        alerts.send(&m, &sample);
        drop(alerts);
        for status in ["down", "down", "up"] {
            let (headers, event) = tokio::time::timeout(Duration::from_secs(4), rx.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(headers["authorization"], "Bearer test");
            assert_eq!(
                event,
                json!({"id":"abc","name":"Router","status":status,"latency":12,"time":10})
            );
        }
        server.abort();
    }
}
