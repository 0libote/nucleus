use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::{fs, io, path::Path};
use url::Url;

const FILE: &str = "dashboard.json";
const EXAMPLE: &str = include_str!("../web/example.json");
const ADDRESS: &str = "127.0.0.1:7576";
type Failure = (StatusCode, String);

#[derive(Deserialize, Serialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Board {
    version: u8,
    title: String,
    groups: Vec<Group>,
}

#[derive(Deserialize, Serialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Group {
    name: String,
    icon: Icon,
    links: Vec<Link>,
}

#[derive(Deserialize, Serialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Icon {
    Server,
    Play,
    Code,
    Home,
    Globe,
    Folder,
}

#[derive(Deserialize, Serialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Link {
    name: String,
    url: String,
}

fn label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 120 && !value.contains(char::is_control)
}

impl Board {
    fn validate(&self) -> Result<(), String> {
        if self.version != 1 || !label(&self.title) || !(1..=12).contains(&self.groups.len()) {
            return Err("Use version 1, a dashboard title and 1–12 groups.".into());
        }
        for (i, group) in self.groups.iter().enumerate() {
            if !label(&group.name) || group.links.len() > 24 {
                return Err(format!(
                    "Group {} needs a name and at most 24 links.",
                    i + 1
                ));
            }
            for (j, link) in group.links.iter().enumerate() {
                if !label(&link.name)
                    || link.url.len() > 2048
                    || !link.url.split_once("://").is_some_and(|(scheme, _)| {
                        matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
                    })
                    || link.url.contains(char::is_whitespace)
                    || !Url::parse(&link.url).is_ok_and(|u| {
                        matches!(u.scheme(), "http" | "https")
                            && u.has_host()
                            && u.username().is_empty()
                            && u.password().is_none()
                    })
                {
                    return Err(format!(
                        "Group {}, link {} needs a name and an HTTP(S) URL without credentials.",
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
        if serde_json::to_vec(self).unwrap().len() > 65536 {
            return Err("Dashboard exceeds 64 KiB.".into());
        }
        Ok(())
    }
}

fn parse(input: &str) -> Result<Board, String> {
    let board: Board = serde_json::from_str(input).map_err(|e| e.to_string())?;
    board.validate()?;
    Ok(board)
}

fn read() -> Result<Option<Board>, Failure> {
    match fs::read_to_string(FILE) {
        Ok(s) => parse(&s)
            .map(Some)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Change {
    base: Option<Board>,
    draft: Board,
}

type Pending = Arc<Mutex<Option<Change>>>;

async fn propose(
    State(pending): State<Pending>,
    Json(change): Json<Change>,
) -> Result<&'static str, Failure> {
    check_change(&change)?;
    *pending.lock().unwrap() = Some(change);
    Ok("http://127.0.0.1:7576/#review")
}

fn check_change(change: &Change) -> Result<(), Failure> {
    change
        .draft
        .validate()
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    if read()? != change.base {
        return Err((
            StatusCode::CONFLICT,
            "Dashboard changed. Export your draft before reloading.".into(),
        ));
    }
    Ok(())
}

async fn save(
    State(pending): State<Pending>,
    Json(change): Json<Change>,
) -> Result<StatusCode, Failure> {
    // One current-thread writer, with no yield between comparison and rename.
    check_change(&change)?;
    let temp = Path::new("dashboard.json.tmp");
    fs::write(temp, serde_json::to_vec_pretty(&change.draft).unwrap())
        .and_then(|_| fs::rename(temp, FILE))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    *pending.lock().unwrap() = None;
    Ok(StatusCode::NO_CONTENT)
}

async fn guard(headers: HeaderMap, req: axum::extract::Request, next: Next) -> Response {
    if headers.get(header::HOST).and_then(|h| h.to_str().ok()) != Some(ADDRESS)
        || headers
            .get(header::ORIGIN)
            .is_some_and(|h| h != "http://127.0.0.1:7576")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(req).await;
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY,
        "default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'".parse().unwrap());
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, path] if cmd == "check" => {
            parse(&fs::read_to_string(path)?)?;
            println!("Valid Nucleus dashboard");
            return Ok(());
        }
        [] => (),
        _ => return Err("Usage: nucleus [check path.json]".into()),
    }
    let app = Router::new()
        .route("/", get(async || Html(include_str!("../web/index.html"))))
        .route(
            "/style.css",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/css")],
                    include_str!("../web/style.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(async || {
                (
                    [(header::CONTENT_TYPE, "text/javascript")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/example.json",
            get(async || ([(header::CONTENT_TYPE, "application/json")], EXAMPLE)),
        )
        .route("/agent.md", get(async || include_str!("../DASHBOARD.md")))
        .route(
            "/draft",
            post(propose).get(async |State(pending): State<Pending>| {
                Json(&*pending.lock().unwrap()).into_response()
            }),
        )
        .route("/board", get(async || read().map(Json)).put(save))
        .route(
            "/validate",
            post(async |Json(board): Json<Board>| {
                board.validate().map_err(|e| (StatusCode::BAD_REQUEST, e))?;
                Ok::<_, Failure>(Json(board))
            }),
        )
        .with_state(Pending::default())
        .layer(DefaultBodyLimit::max(256 * 1024))
        .layer(middleware::from_fn(guard));
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    println!("Nucleus at http://{ADDRESS}");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editable_round_trip() {
        let mut b = parse(EXAMPLE).unwrap();
        b.groups[0].links.reverse();
        assert_eq!(parse(&serde_json::to_string(&b).unwrap()).unwrap(), b);
    }
    #[test]
    fn rejects_unsafe_and_unknown_input() {
        for url in [
            "javascript:alert(1)",
            "data:text/html,a",
            "https://user:password@example.org",
            "//example.org",
        ] {
            assert!(parse(&EXAMPLE.replace("https://pve.home.arpa:8006", url)).is_err());
        }
        assert!(parse(&EXAMPLE.replacen('{', "{\"css\":\"x\",", 1)).is_err());
        assert!(parse(&EXAMPLE.replace("Home lab", "  ")).is_err());
    }
}
