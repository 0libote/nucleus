use axum::{Json, http::StatusCode};
use serde::Serialize;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

#[derive(Clone, Copy)]
enum Channel {
    Main,
    Nightly,
    Stable,
}

impl Channel {
    fn installed() -> (Self, &'static str) {
        let version = env!("CARGO_PKG_VERSION");
        if let Some((_, sha)) = version.split_once("-nightly.g") {
            (Self::Nightly, sha)
        } else if let Some(sha) = option_env!("NUCLEUS_MAIN_SHA") {
            (Self::Main, sha)
        } else {
            (Self::Stable, version)
        }
    }

    fn latest(self, body: &str) -> Option<String> {
        let value = body.trim();
        if matches!(self, Self::Stable) {
            version(value)?;
            return Some(value.to_owned());
        }
        (value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| value[..12].to_owned())
    }

    fn available(self, current: &str, latest: &str) -> bool {
        match self {
            Self::Stable => version(latest) > version(current),
            _ => !current.starts_with(latest),
        }
    }

    async fn fetch(self) -> Option<String> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent(concat!("nucleus/", env!("CARGO_PKG_VERSION")))
            .build()
            .ok()?;
        let response =
            match self {
                Self::Main => client
                    .get("https://api.github.com/repos/0libote/nucleus/commits/main")
                    .header("Accept", "application/vnd.github.sha"),
                Self::Nightly => client
                    .get("https://github.com/0libote/nucleus/releases/download/nightly/VERSION"),
                Self::Stable => client
                    .get("https://github.com/0libote/nucleus/releases/latest/download/VERSION"),
            }
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        self.latest(&response.text().await.ok()?)
    }
}

fn version(tag: &str) -> Option<[u64; 3]> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let numbers = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(numbers)
}

fn marker() -> Option<PathBuf> {
    std::env::var_os("NUCLEUS_UPDATE_REQUEST")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

#[derive(Serialize)]
pub struct Update {
    channel: &'static str,
    current: &'static str,
    latest: Option<String>,
    available: bool,
    managed: bool,
    pending: bool,
    container: bool,
}

static CACHE: Mutex<Option<(Instant, Option<String>)>> = Mutex::const_new(None);

pub async fn check() -> Json<Update> {
    let (channel, current) = Channel::installed();
    let mut cache = CACHE.lock().await;
    let latest = match &*cache {
        Some((time, value))
            if time.elapsed() < Duration::from_secs(if value.is_some() { 300 } else { 30 }) =>
        {
            value.clone()
        }
        _ => {
            let value = channel.fetch().await;
            *cache = Some((Instant::now(), value.clone()));
            value
        }
    };
    let path = marker();
    Json(Update {
        channel: match channel {
            Channel::Main => "Main",
            Channel::Nightly => "Nightly",
            Channel::Stable => "Stable",
        },
        current: current
            .get(..12)
            .filter(|_| matches!(channel, Channel::Main))
            .unwrap_or(current),
        available: latest
            .as_deref()
            .is_some_and(|target| channel.available(current, target)),
        latest,
        managed: path.is_some(),
        pending: path.is_some_and(|p| p.exists()),
        container: std::env::var("NUCLEUS_CONTAINER").as_deref() == Ok("1"),
    })
}

pub async fn request(Json(target): Json<String>) -> Result<StatusCode, StatusCode> {
    let path = marker().ok_or(StatusCode::FORBIDDEN)?;
    let Json(update) = check().await;
    if !update.available || update.latest.as_ref() != Some(&target) {
        return Err(StatusCode::CONFLICT);
    }
    create_request(path)
}

fn create_request(path: PathBuf) -> Result<StatusCode, StatusCode> {
    match std::fs::File::create_new(path) {
        Ok(_) => Ok(StatusCode::ACCEPTED),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(StatusCode::CONFLICT),
        Err(_) => Err(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_channels_compare_the_installed_prefix() {
        let sha = "ae88ab7b70d31dbbe87e802702b228f2135b8ddb";
        for channel in [Channel::Nightly, Channel::Main] {
            let latest = channel.latest(&format!("{sha}\n")).unwrap();
            assert_eq!(latest, &sha[..12]);
            assert!(!channel.available(&sha[..12], &latest));
            assert!(channel.available("123456789abc", &latest));
            assert!(channel.latest("invalid").is_none());
            assert!(channel.latest("v1.0.0").is_none());
        }
    }

    #[test]
    fn stable_only_advances() {
        assert!(Channel::Stable.available("1.9.9", "v1.10.0"));
        assert!(!Channel::Stable.available("1.10.0", "1.10.0"));
        assert!(!Channel::Stable.available("2.0.0", "v1.10.0"));
        assert!(Channel::Stable.latest("nightly").is_none());
    }

    #[test]
    fn requests_never_replace_an_existing_file() {
        let path = std::env::temp_dir().join(format!("nucleus-request-{}", std::process::id()));
        assert_eq!(create_request(path.clone()), Ok(StatusCode::ACCEPTED));
        std::fs::write(&path, "pending").unwrap();
        assert_eq!(create_request(path.clone()), Err(StatusCode::CONFLICT));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pending");
        std::fs::remove_file(path).unwrap();
    }
}
