use reqwest::{
    Certificate, Client,
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
    redirect::Policy,
};
use serde::{Deserialize, de::DeserializeOwned};
use std::{collections::HashMap, env, fs, time::Duration};
use url::{Host, Url};

#[derive(Deserialize)]
struct Config {
    link: String,
    base_url: String,
    ca_pem: Option<String>,
    #[serde(flatten)]
    service: Service,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Service {
    Proxmox { token_env: String },
    Docker { token_env: Option<String> },
    Jellyfin { token_env: String },
    Kuma { slug: String },
}

#[derive(Clone)]
pub struct Adapter {
    client: Client,
    endpoint: Url,
    summarize: fn(&[u8]) -> Result<String, String>,
}

pub fn load() -> Result<HashMap<String, Adapter>, String> {
    let Some(path) = env::var_os("NUCLEUS_INTEGRATIONS") else {
        return Ok(HashMap::new());
    };
    let input = fs::read(path).map_err(|e| format!("Cannot read NUCLEUS_INTEGRATIONS: {e}"))?;
    parse(&input, |name| env::var(name).ok())
}

fn parse(
    input: &[u8],
    secret: impl Fn(&str) -> Option<String>,
) -> Result<HashMap<String, Adapter>, String> {
    let configs: Vec<Config> = serde_json::from_slice(input).map_err(|e| {
        format!(
            "Invalid integration at line {}, column {}",
            e.line(),
            e.column()
        )
    })?;
    let mut adapters = HashMap::new();
    for (index, config) in configs.into_iter().enumerate() {
        let adapter = config
            .build(&secret)
            .map_err(|e| format!("Integration {}: {e}", index + 1))?;
        if adapters.insert(config.link, adapter).is_some() {
            return Err("Duplicate integration link".into());
        }
    }
    Ok(adapters)
}

fn http_url(raw: &str) -> Result<Url, &'static str> {
    Url::parse(raw)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
                && !raw.contains(char::is_whitespace)
        })
        .ok_or("Expected HTTP(S) URL without credentials")
}

impl Config {
    fn build(&self, secret: &impl Fn(&str) -> Option<String>) -> Result<Adapter, &'static str> {
        http_url(&self.link)?;
        let mut endpoint = http_url(&self.base_url)?;
        let local = match endpoint.host() {
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            _ => false,
        };
        if endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || (endpoint.scheme() != "https" && !local)
        {
            return Err("Use HTTPS or loopback HTTP for base_url, without query or fragment");
        }

        let mut headers = HeaderMap::new();
        let mut authorize = |header, prefix: &str, name: &str| {
            let token = secret(name)
                .filter(|s| !s.is_empty() && !s.contains(char::is_whitespace))
                .ok_or("Missing or invalid token environment variable")?;
            let mut value =
                HeaderValue::from_str(&format!("{prefix}{token}")).map_err(|_| "Invalid token")?;
            value.set_sensitive(true);
            headers.insert(header, value);
            Ok::<_, &'static str>(())
        };
        let summarize: fn(&[u8]) -> Result<String, String> = match &self.service {
            Service::Proxmox { token_env } => {
                authorize(AUTHORIZATION, "PVEAPIToken=", token_env)?;
                append(&mut endpoint, "api2/json/cluster/resources");
                proxmox
            }
            Service::Docker { token_env } => {
                if let Some(name) = token_env {
                    authorize(AUTHORIZATION, "Bearer ", name)?;
                }
                append(&mut endpoint, "containers/json");
                endpoint.set_query(Some("all=true"));
                docker
            }
            Service::Jellyfin { token_env } => {
                authorize(
                    reqwest::header::HeaderName::from_static("x-emby-token"),
                    "",
                    token_env,
                )?;
                append(&mut endpoint, "Items/Counts");
                jellyfin
            }
            Service::Kuma { slug } => {
                if slug.is_empty()
                    || !slug
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                {
                    return Err("Invalid Kuma status page slug");
                }
                append(&mut endpoint, &format!("api/status-page/heartbeat/{slug}"));
                kuma
            }
        };

        let mut client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(5))
            .default_headers(headers);
        if let Some(path) = &self.ca_pem {
            let pem = fs::read(path).map_err(|_| "Cannot read ca_pem")?;
            client = client
                .add_root_certificate(Certificate::from_pem(&pem).map_err(|_| "Invalid ca_pem")?);
        }
        Ok(Adapter {
            client: client
                .build()
                .map_err(|_| "Cannot build integration client")?,
            endpoint,
            summarize,
        })
    }
}

fn append(url: &mut Url, path: &str) {
    url.path_segments_mut()
        .unwrap()
        .pop_if_empty()
        .extend(path.split('/'));
}

impl Adapter {
    pub async fn fetch(&self) -> Result<String, String> {
        let mut response = self
            .client
            .get(self.endpoint.clone())
            .send()
            .await
            .map_err(|_| "Integration unavailable")?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status().as_u16()));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "Incomplete response")? {
            if body.len() + chunk.len() > 4 * 1024 * 1024 {
                return Err("Integration response too large".into());
            }
            body.extend_from_slice(&chunk);
        }
        (self.summarize)(&body)
    }
}

fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T, String> {
    serde_json::from_slice(body).map_err(|_| "Invalid integration response".into())
}

fn proxmox(body: &[u8]) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Cluster {
        data: Vec<Resource>,
    }
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "lowercase")]
    enum Resource {
        Node {
            status: String,
        },
        #[serde(rename = "qemu", alias = "lxc")]
        Guest {
            status: String,
            template: Option<u8>,
        },
        #[serde(other)]
        Other,
    }
    let Cluster { data } = decode(body)?;
    let (mut nodes, mut online, mut guests, mut running) = (0, 0, 0, 0);
    for item in data {
        match item {
            Resource::Node { status } => {
                nodes += 1;
                online += i32::from(status == "online");
            }
            Resource::Guest {
                status,
                template: None | Some(0),
            } => {
                guests += 1;
                running += i32::from(status == "running");
            }
            _ => {}
        }
    }
    Ok(format!(
        "Nodes online {online}/{nodes} · Guests running {running}/{guests}"
    ))
}

fn docker(body: &[u8]) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Container {
        #[serde(rename = "State")]
        state: String,
    }
    let containers: Vec<Container> = decode(body)?;
    let running = containers.iter().filter(|c| c.state == "running").count();
    Ok(format!("{running}/{} containers running", containers.len()))
}

fn jellyfin(body: &[u8]) -> Result<String, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Counts {
        movie_count: u64,
        series_count: u64,
    }
    let Counts {
        movie_count,
        series_count,
    } = decode(body)?;
    Ok(format!("{movie_count} movies · {series_count} series"))
}

fn kuma(body: &[u8]) -> Result<String, String> {
    #[derive(Deserialize)]
    struct Page {
        #[serde(rename = "heartbeatList")]
        monitors: HashMap<u64, Vec<Heartbeat>>,
    }
    #[derive(Deserialize)]
    struct Heartbeat {
        status: u8,
    }

    let Page { monitors } = decode(body)?;
    let total = monitors.len();
    let (mut up, mut down, mut pending, mut maintenance, mut unknown) = (0usize, 0, 0, 0, 0usize);
    for history in monitors.values() {
        match history.last().map(|beat| beat.status) {
            Some(0) => down += 1,
            Some(1) => up += 1,
            Some(2) => pending += 1,
            Some(3) => maintenance += 1,
            _ => unknown += 1,
        }
    }
    if unknown == total {
        return Err("No usable Kuma heartbeats".into());
    }
    let noun = if total == 1 { "monitor" } else { "monitors" };
    let mut summary = format!("{up}/{total} {noun} up");
    for (count, label) in [
        (down, "down"),
        (pending, "pending"),
        (maintenance, "in maintenance"),
        (unknown, "unknown"),
    ] {
        if count > 0 {
            summary.push_str(&format!(" · {count} {label}"));
        }
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, extract::Request, http::StatusCode, routing::get};
    use serde_json::json;

    #[tokio::test(flavor = "current_thread")]
    async fn fetches_only_the_expected_resources() {
        let app = Router::new()
            .route("/prefix/api2/json/cluster/resources", get(|req: Request| async move {
                assert_eq!(req.headers()[AUTHORIZATION], "PVEAPIToken=test");
                r#"{"data":[{"type":"node","status":"online"},{"type":"qemu","status":"stopped"},{"type":"lxc","status":"running"},{"type":"qemu","template":1,"status":"stopped"},{"type":"storage"}]}"#
            }))
            .route("/prefix/containers/json", get(|req: Request| async move {
                assert_eq!(req.uri().query(), Some("all=true"));
                assert_eq!(req.headers()[AUTHORIZATION], "Bearer test");
                r#"[{"State":"running"},{"State":"exited"},{"State":"paused"}]"#
            }))
            .route("/prefix/Items/Counts", get(|req: Request| async move {
                assert_eq!(req.headers()["x-emby-token"], "test");
                r#"{"MovieCount":45,"SeriesCount":7,"EpisodeCount":400}"#
            }))
            .route("/redirect/Items/Counts", get(|| async {
                axum::response::Redirect::temporary("/prefix/Items/Counts")
            }))
            .route("/private/Items/Counts", get(|| async {
                (StatusCode::UNAUTHORIZED, "secret error text")
            }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        for (kind, prefix, expected) in [
            (
                "proxmox",
                "prefix",
                Ok("Nodes online 1/1 · Guests running 1/2"),
            ),
            ("docker", "prefix", Ok("1/3 containers running")),
            ("jellyfin", "prefix", Ok("45 movies · 7 series")),
            ("jellyfin", "redirect", Err("HTTP 307")),
            ("jellyfin", "private", Err("HTTP 401")),
        ] {
            let link = "https://Board.example/#view";
            let input = json!([{"kind":kind, "link":link, "base_url":format!("http://{addr}/{prefix}/"), "token_env":"TOKEN"}]);
            let adapters = parse(input.to_string().as_bytes(), |name| {
                assert_eq!(name, "TOKEN");
                Some("test".into())
            })
            .unwrap();
            assert_eq!(
                adapters[link]
                    .fetch()
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                expected
            );
        }
        task.abort();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn fetches_public_kuma_heartbeats_without_credentials() {
        let app = Router::new().route(
            "/prefix/api/status-page/heartbeat/home-lab",
            get(|req: Request| async move {
                assert!(req.uri().query().is_none());
                assert!(!req.headers().contains_key(AUTHORIZATION));
                assert!(!req.headers().contains_key("x-emby-token"));
                axum::Json(json!({
                    "heartbeatList": {
                        "1": [{"status":0},{"status":1,"ping":12}],
                        "2": [{"status":1},{"status":0}],
                        "3": [{"status":2}],
                        "4": [{"status":3}],
                        "5": [],
                        "6": [{"status":99}]
                    },
                    "uptimeList": {"2_24":1}
                }))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let link = "https://board/status/home-lab";
        for (slug, expected) in [
            (
                "home-lab",
                Ok("1/6 monitors up · 1 down · 1 pending · 1 in maintenance · 2 unknown"),
            ),
            ("missing", Err("HTTP 404")),
        ] {
            let input = json!([{"kind":"kuma","slug":slug,"link":link,"base_url":format!("http://{addr}/prefix/")}]);
            let adapters = parse(input.to_string().as_bytes(), |_| {
                panic!("unexpected secret lookup")
            })
            .unwrap();
            assert_eq!(
                adapters[link]
                    .fetch()
                    .await
                    .as_deref()
                    .map_err(String::as_str),
                expected
            );
        }
        task.abort();
    }

    #[test]
    fn kuma_rejects_invalid_config_and_unusable_readings() {
        let mut entry = json!({"kind":"kuma","link":"https://board","base_url":"https://api"});
        let invalid = |entry: &serde_json::Value| {
            parse(json!([entry]).to_string().as_bytes(), |_| None).is_err()
        };
        assert!(invalid(&entry));
        for slug in ["", "..", "../private", "a?b", "a#b", "a%2fb", "a b"] {
            entry["slug"] = json!(slug);
            assert!(invalid(&entry));
        }
        entry["slug"] = json!("home");
        entry["token_env"] = json!("TOKEN");
        assert!(invalid(&entry));
        for body in [
            json!({}),
            json!({"heartbeatList":{}}),
            json!({"heartbeatList":{"1":[]}}),
            json!({"heartbeatList":{"1":[{"status":9}]}}),
            json!({"heartbeatList":{"1":[{"status":1},{}]}}),
        ] {
            assert!(kuma(body.to_string().as_bytes()).is_err());
        }
        assert_eq!(
            kuma(br#"{"heartbeatList":{"1":[{"status":0}]}}"#).unwrap(),
            "0/1 monitor up · 1 down"
        );
    }

    #[test]
    fn validates_config_and_rejects_malformed_responses() {
        let entry = json!({"kind":"docker","link":"https://board","base_url":"https://api"});
        let read = |value: serde_json::Value| parse(value.to_string().as_bytes(), |_| None);
        assert!(read(json!([entry])).is_ok());
        assert!(read(json!([entry, entry])).is_err());
        for url in [
            "http://api",
            "https://user:password@api",
            "https://api/?token=x",
            "file:///tmp",
        ] {
            let mut bad = entry.clone();
            bad["base_url"] = json!(url);
            assert!(read(json!([bad])).is_err());
        }
        let mut bad = entry.clone();
        bad["token"] = json!("raw");
        assert!(read(json!([bad])).is_err());
        let mut missing = entry;
        missing["token_env"] = json!("UNSET");
        assert!(read(json!([missing])).is_err());
        assert!(proxmox(br#"{"data":null}"#).is_err());
        assert!(docker(br#"[{}]"#).is_err());
        assert!(jellyfin(br#"{"MovieCount":1}"#).is_err());
    }
}
