use super::Monitor;
use hickory_proto::{
    op::{Message, MessageType, OpCode, Query, ResponseCode},
    rr::{Name, RData, RecordType},
};
use reqwest::{Client, Method, tls::TlsInfo};
use serde_json::Value;
use std::{
    net::{IpAddr, SocketAddr},
    process::Stdio,
};
use tokio::{
    net::{TcpStream, UdpSocket, lookup_host},
    process::Command,
};
use tokio_tungstenite::{MaybeTlsStream, client_async_tls};
use url::Url;

const BODY_LIMIT: usize = 1024 * 1024;

enum Probe<'a> {
    Http(Url, Method, Content<'a>, bool),
    WebSocket(Url),
    Tcp,
    Ping,
    Steam,
    Dns(SocketAddr, Query, Option<IpAddr>),
}

enum Content<'a> {
    Status,
    Keyword(&'a str),
    Json(&'a str, &'a str),
    Docker,
}

fn hostname(s: &str) -> bool {
    let name = s.strip_suffix('.').unwrap_or(s);
    name.len() <= 253
        && name.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

fn parse(m: &Monitor) -> Result<Probe<'_>, &'static str> {
    let target = m.target.as_str();
    let options = &m.options;
    let string = |key: &str| {
        options[key]
            .as_str()
            .ok_or("Missing or invalid check option")
    };
    let url = |schemes: &[&str]| {
        Url::parse(target)
            .ok()
            .filter(|u| {
                target.split_once("://").is_some_and(|(scheme, rest)| {
                    scheme.eq_ignore_ascii_case(u.scheme()) && !rest.starts_with('/')
                }) && !target.contains('\\')
                    && !target.contains(char::is_control)
                    && !target.contains(char::is_whitespace)
                    && schemes.contains(&u.scheme())
                    && u.has_host()
                    && u.port() != Some(0)
                    && u.fragment().is_none()
                    && u.username().is_empty()
                    && u.password().is_none()
            })
            .ok_or("Expected an absolute URL without credentials or fragment")
    };
    match m.kind.as_str() {
        "http" | "keyword" | "json" | "docker" => {
            let method = match options.get("method") {
                None => Method::GET,
                Some(v) if v == "GET" => Method::GET,
                Some(v) if v == "HEAD" && m.kind == "http" => Method::HEAD,
                _ => return Err("Invalid method for this check"),
            };
            let invert = match options.get("invert") {
                None => false,
                Some(v) => v.as_bool().ok_or("Expected boolean invert option")?,
            };
            let content = match m.kind.as_str() {
                "keyword" => {
                    let keyword = string("keyword")?;
                    if keyword.is_empty() {
                        return Err("Keyword is required");
                    }
                    Content::Keyword(keyword)
                }
                "json" => {
                    let pointer = string("pointer")?;
                    if (!pointer.is_empty() && !pointer.starts_with('/'))
                        || pointer
                            .split('~')
                            .skip(1)
                            .any(|s| !s.starts_with(['0', '1']))
                    {
                        return Err("Invalid JSON pointer");
                    }
                    Content::Json(pointer, string("expected")?)
                }
                "docker" if invert => return Err("Docker checks cannot be inverted"),
                "docker" => Content::Docker,
                _ => Content::Status,
            };
            Ok(Probe::Http(
                url(&["http", "https"])?,
                method,
                content,
                invert,
            ))
        }
        "websocket" => Ok(Probe::WebSocket(url(&["ws", "wss"])?)),
        "tcp" | "steam" => {
            let valid = target.parse::<SocketAddr>().is_ok_and(|a| a.port() != 0)
                || target.rsplit_once(':').is_some_and(|(host, port)| {
                    hostname(host) && port.parse::<u16>().is_ok_and(|p| p != 0)
                });
            if !valid {
                return Err("Expected host:port");
            }
            Ok(if m.kind == "tcp" {
                Probe::Tcp
            } else {
                Probe::Steam
            })
        }
        "ping" if hostname(target) || target.parse::<IpAddr>().is_ok() => Ok(Probe::Ping),
        "ping" => Err("Expected hostname or IP address"),
        "dns" => {
            if !hostname(target) {
                return Err("Expected a DNS name");
            }
            let mut name = Name::from_ascii(target).map_err(|_| "Invalid DNS name")?;
            name.set_fqdn(true);
            let server = string("server")?
                .parse::<SocketAddr>()
                .ok()
                .filter(|s| s.port() != 0)
                .ok_or("Expected DNS server IP:port")?;
            let record = match options.get("record") {
                None => RecordType::A,
                Some(v) if v == "A" => RecordType::A,
                Some(v) if v == "AAAA" => RecordType::AAAA,
                _ => return Err("Expected A or AAAA"),
            };
            let expected = match options.get("expected") {
                None => None,
                Some(v) if v == "" => None,
                Some(_) => Some(
                    string("expected")?
                        .parse::<IpAddr>()
                        .ok()
                        .filter(|ip| ip.is_ipv4() == (record == RecordType::A))
                        .ok_or("Expected address must match DNS record type")?,
                ),
            };
            Ok(Probe::Dns(server, Query::query(name, record), expected))
        }
        _ => Err("Unknown monitor kind"),
    }
}

pub fn validate(m: &Monitor) -> Result<(), String> {
    if m.kind == "push" && m.target.is_empty() {
        return Ok(());
    }
    parse(m).map(|_| ()).map_err(String::from)
}

pub async fn check(client: &Client, m: &Monitor) -> Result<String, String> {
    match parse(m)? {
        Probe::Http(url, method, content, invert) => {
            http(client, url, method, content, invert).await
        }
        Probe::WebSocket(url) => {
            let address = &url[url::Position::BeforeHost..url::Position::AfterHost];
            let port = url
                .port_or_known_default()
                .ok_or("Missing WebSocket port")?;
            let stream = TcpStream::connect(format!("{address}:{port}"))
                .await
                .map_err(|_| "WebSocket connection failed")?;
            let (mut socket, _) = client_async_tls(url.as_str(), stream)
                .await
                .map_err(|_| "WebSocket handshake failed")?;
            let mut message = String::from("WebSocket connected");
            if let MaybeTlsStream::Rustls(tls) = socket.get_ref()
                && let Some(cert) = tls.get_ref().1.peer_certificates().and_then(|c| c.first())
            {
                expiry(&mut message, cert.as_ref());
            }
            let _ = socket.close(None).await;
            Ok(message)
        }
        Probe::Tcp => {
            TcpStream::connect(&m.target)
                .await
                .map_err(|_| "TCP connection failed")?;
            Ok("TCP connected".into())
        }
        Probe::Ping => {
            let status = Command::new("ping")
                .args(["-n", "-c", "1", &m.target])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .status()
                .await
                .map_err(|_| "Cannot run ping")?;
            if status.success() {
                Ok("Ping replied".into())
            } else if status.code() == Some(2) {
                Err("Ping error, check name resolution and ICMP permissions".into())
            } else {
                Err("Ping failed".into())
            }
        }
        Probe::Steam => {
            let address = lookup_host(&m.target)
                .await
                .map_err(|_| "Steam lookup failed")?
                .next()
                .ok_or("No Steam address")?;
            steam(udp(address).await?).await
        }
        Probe::Dns(server, query, expected) => dns(udp(server).await?, query, expected).await,
    }
}

fn expiry(message: &mut String, der: &[u8]) {
    if let Ok((_, cert)) = x509_parser::parse_x509_certificate(der)
        && let Some(left) = cert.validity().time_to_expiration()
    {
        message.push_str(&format!(" · TLS expires in {}d", left.whole_days()));
    }
}

async fn http(
    client: &Client,
    url: Url,
    method: Method,
    content: Content<'_>,
    invert: bool,
) -> Result<String, String> {
    let mut response = client
        .request(method, url)
        .send()
        .await
        .map_err(|_| "HTTP request failed")?;
    let status = response.status();
    let mut message = format!("HTTP {}", status.as_u16());
    if let Some(cert) = response
        .extensions()
        .get::<TlsInfo>()
        .and_then(TlsInfo::peer_certificate)
    {
        expiry(&mut message, cert);
    }
    if matches!(content, Content::Status) {
        return if status.is_success() != invert {
            Ok(message)
        } else {
            Err(message)
        };
    }
    if !status.is_success() {
        return Err(message);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "HTTP body read failed")?
    {
        if chunk.len() > BODY_LIMIT - body.len() {
            return Err("Response exceeds 1 MiB".into());
        }
        body.extend_from_slice(&chunk);
    }
    content.verify(&body, invert)?;
    Ok(message)
}

impl Content<'_> {
    fn verify(&self, body: &[u8], invert: bool) -> Result<(), &'static str> {
        let json = || serde_json::from_slice::<Value>(body).map_err(|_| "Invalid JSON response");
        match self {
            Self::Keyword(keyword) => {
                if std::str::from_utf8(body)
                    .map_err(|_| "Invalid UTF-8 response")?
                    .contains(keyword)
                    == invert
                {
                    return Err("Keyword condition failed");
                }
            }
            Self::Json(pointer, expected) => {
                let data = json()?;
                let value = data.pointer(pointer).ok_or("JSON pointer not found")?;
                let matched = match value {
                    Value::String(s) => s == expected,
                    other => serde_json::from_str::<Value>(expected).is_ok_and(|v| &v == other),
                };
                if matched == invert {
                    return Err("JSON condition failed");
                }
            }
            Self::Docker => {
                let data = json()?;
                let state = &data["State"];
                if state["Running"] != true
                    || state["Paused"] == true
                    || state["Restarting"] == true
                {
                    return Err("Container not running");
                }
                if let Some(health) = state.get("Health")
                    && health["Status"] != "healthy"
                {
                    return Err("Container not healthy");
                }
            }
            Self::Status => {}
        }
        Ok(())
    }
}

async fn udp(peer: SocketAddr) -> Result<UdpSocket, &'static str> {
    let local = if peer.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(local)
        .await
        .map_err(|_| "UDP bind failed")?;
    socket
        .connect(peer)
        .await
        .map_err(|_| "UDP connection failed")?;
    Ok(socket)
}

async fn exchange<'a>(
    socket: &UdpSocket,
    request: &[u8],
    buffer: &'a mut [u8],
) -> Result<&'a [u8], &'static str> {
    socket.send(request).await.map_err(|_| "UDP send failed")?;
    let n = socket
        .recv(buffer)
        .await
        .map_err(|_| "UDP receive failed")?;
    if n == buffer.len() {
        return Err("UDP response too large");
    }
    Ok(&buffer[..n])
}

async fn dns(socket: UdpSocket, query: Query, expected: Option<IpAddr>) -> Result<String, String> {
    let mut id = [0; 2];
    getrandom::fill(&mut id).map_err(|_| "Cannot generate DNS ID")?;
    let mut request = Message::new(u16::from_be_bytes(id), MessageType::Query, OpCode::Query);
    request.metadata.recursion_desired = true;
    request.add_query(query.clone());
    let wire = request.to_vec().map_err(|_| "Invalid DNS query")?;
    let mut buffer = [0; 4097];
    let bytes = exchange(&socket, &wire, &mut buffer).await?;
    let reply = Message::from_vec(bytes).map_err(|_| "Invalid DNS response")?;
    if reply.metadata.message_type != MessageType::Response
        || reply.metadata.id != request.metadata.id
        || reply.metadata.op_code != request.metadata.op_code
        || reply.queries != request.queries
        || reply.metadata.truncation
        || reply.metadata.response_code != ResponseCode::NoError
    {
        return Err("DNS query failed".into());
    }
    let mut name = query.name();
    for _ in 0..=reply.answers.len() {
        let mut alias = None;
        for record in reply
            .answers
            .iter()
            .filter(|r| &r.name == name && r.dns_class == query.query_class())
        {
            if let RData::CNAME(cname) = &record.data {
                alias = Some(&cname.0);
            } else if record.record_type() == query.query_type()
                && let Some(ip) = record.data.ip_addr()
                && expected.is_none_or(|e| e == ip)
            {
                return Ok(format!("DNS {} matched", query.query_type()));
            }
        }
        let Some(next) = alias else { break };
        name = next;
    }
    Err("No matching DNS address".into())
}

async fn steam(socket: UdpSocket) -> Result<String, String> {
    let mut request = b"\xff\xff\xff\xffTSource Engine Query\0".to_vec();
    let mut buffer = [0; 4097];
    let mut reply = exchange(&socket, &request, &mut buffer).await?;
    if let [255, 255, 255, 255, b'A', challenge @ ..] = reply
        && challenge.len() == 4
    {
        request.extend_from_slice(challenge);
        reply = exchange(&socket, &request, &mut buffer).await?;
    }
    let [255, 255, 255, 255, b'I', _, fields @ ..] = reply else {
        return Err("Invalid Steam response".into());
    };
    // A2S_INFO has four NUL-terminated strings before the app ID and player counts.
    let data = fields
        .splitn(5, |b| *b == 0)
        .nth(4)
        .ok_or("Incomplete Steam response")?;
    if data.len() < 10 || !data[9..].contains(&0) {
        return Err("Incomplete Steam response".into());
    }
    Ok(format!("Steam {}/{} players", data[2], data[3]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::net::TcpListener;

    async fn check(client: &Client, m: &Monitor) -> Result<String, String> {
        tokio::time::timeout(
            std::time::Duration::from_secs(m.timeout),
            super::check(client, m),
        )
        .await
        .expect("check timed out")
    }

    fn monitor(kind: &str, target: &str, options: Value) -> Monitor {
        Monitor {
            id: String::new(),
            name: "test".into(),
            kind: kind.into(),
            target: target.into(),
            interval: 60,
            timeout: 5,
            retries: 0,
            paused: false,
            tags: vec![],
            options,
        }
    }

    #[test]
    fn validates_targets_and_options() {
        for (kind, target, options) in [
            ("ping", "-f", json!({})),
            ("ping", "host; echo x", json!({})),
            ("http", "https://user:pass@example.org", json!({})),
            ("http", "https://host", json!({"method":"POST"})),
            ("websocket", "https://host", json!({})),
            ("docker", "unix:///run/docker.sock", json!({})),
            (
                "keyword",
                "https://host",
                json!({"keyword":"a","method":"HEAD"}),
            ),
            (
                "json",
                "https://host",
                json!({"pointer":"/a~2","expected":"x"}),
            ),
            (
                "dns",
                "host",
                json!({"server":"127.0.0.1:53","expected":"::1"}),
            ),
            ("tcp", "host:0", json!({})),
            ("steam", "host", json!({})),
        ] {
            assert!(validate(&monitor(kind, target, options)).is_err(), "{kind}");
        }
        for (kind, target) in [
            ("tcp", "[::1]:80"),
            ("ping", "::1"),
            ("steam", "game.lan:27015"),
            ("websocket", "wss://host/"),
        ] {
            validate(&monitor(kind, target, json!({}))).unwrap();
        }
    }

    #[test]
    fn predicates_require_valid_content_even_when_inverted() {
        let predicate = Content::Json("/a~1b/0", "false");
        let body = br#"{"a/b":[false]}"#;
        predicate.verify(body, false).unwrap();
        assert!(predicate.verify(body, true).is_err());
        assert!(predicate.verify(b"{}", true).is_err());
        assert!(predicate.verify(b"bad", true).is_err());
        Content::Keyword("offline").verify(b"online", true).unwrap();
        assert!(Content::Keyword("offline").verify(&[255], true).is_err());
        Content::Docker
            .verify(br#"{"State":{"Running":true}}"#, false)
            .unwrap();
        assert!(
            Content::Docker
                .verify(
                    br#"{"State":{"Running":true,"Health":{"Status":"unhealthy"}}}"#,
                    false
                )
                .is_err()
        );
    }

    #[tokio::test]
    async fn http_checks_bound_bodies_and_hide_secrets() {
        use axum::{Router, http::StatusCode, routing::get};
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = Router::new()
            .route("/", get(|| async { "OK" }))
            .route("/large", get(|| async { "a".repeat(BODY_LIMIT + 1) }))
            .route(
                "/bad",
                get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "private") }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let probe = |kind, path: &str, options| {
            monitor(
                kind,
                &format!("http://{address}/{path}?token=secret"),
                options,
            )
        };
        check(&client, &probe("keyword", "", json!({"keyword":"OK"})))
            .await
            .unwrap();
        assert_eq!(
            check(&client, &probe("keyword", "large", json!({"keyword":"a"})))
                .await
                .unwrap_err(),
            "Response exceeds 1 MiB"
        );
        assert_eq!(
            check(
                &client,
                &probe("keyword", "bad", json!({"keyword":"private","invert":true}))
            )
            .await
            .unwrap_err(),
            "HTTP 500"
        );
        check(
            &client,
            &probe("http", "bad", json!({"invert":true,"method":"HEAD"})),
        )
        .await
        .unwrap();
        server.abort();
    }

    #[tokio::test]
    async fn tcp_and_websocket_handshake() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let client = Client::new();
        check(&client, &monitor("tcp", &address, json!({})))
            .await
            .unwrap();
        drop(listener.accept().await.unwrap());
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            tokio_tungstenite::accept_async(stream).await.unwrap()
        });
        check(
            &client,
            &monitor("websocket", &format!("ws://{address}/"), json!({})),
        )
        .await
        .unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn dns_matches_only_the_requested_name_and_address() {
        use hickory_proto::rr::{Record, rdata::A};
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let m = monitor(
            "dns",
            "test.invalid",
            json!({"server":server.local_addr().unwrap().to_string(),"expected":"127.0.0.1"}),
        );
        let task = tokio::spawn(async move {
            let mut buf = [0; 512];
            for name in ["other.invalid.", "test.invalid."] {
                let (n, peer) = server.recv_from(&mut buf).await.unwrap();
                let mut msg = Message::from_vec(&buf[..n]).unwrap();
                msg.metadata.message_type = MessageType::Response;
                msg.add_answer(Record::from_rdata(
                    Name::from_ascii(name).unwrap(),
                    60,
                    RData::A(A::new(127, 0, 0, 1)),
                ));
                server.send_to(&msg.to_vec().unwrap(), peer).await.unwrap();
            }
        });
        let client = Client::new();
        assert!(check(&client, &m).await.is_err());
        check(&client, &m).await.unwrap();
        task.await.unwrap();
    }

    #[tokio::test]
    async fn steam_answers_a_single_challenge() {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let m = monitor(
            "steam",
            &server.local_addr().unwrap().to_string(),
            json!({}),
        );
        let task = tokio::spawn(async move {
            let mut buf = [0; 64];
            let (n, peer) = server.recv_from(&mut buf).await.unwrap();
            assert_eq!(&buf[..n], b"\xff\xff\xff\xffTSource Engine Query\0");
            server
                .send_to(b"\xff\xff\xff\xffA1234", peer)
                .await
                .unwrap();
            let (len, source) = server.recv_from(&mut buf).await.unwrap();
            assert_eq!(peer, source);
            assert_eq!(&buf[n..len], b"1234");
            server.send_to(b"\xff\xff\xff\xffI\x11server\0map\0folder\0game\0\0\0\x05\x10\0dl\0\0version\0",peer).await.unwrap();
        });
        assert_eq!(
            check(&Client::new(), &m).await.unwrap(),
            "Steam 5/16 players"
        );
        task.await.unwrap();
    }
}
