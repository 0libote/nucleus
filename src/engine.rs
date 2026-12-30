use axum::{Json, Router, extract::State, routing::get};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    task::JoinSet,
    time::{Instant, MissedTickBehavior, timeout},
};

#[derive(Serialize)]
struct Reading<'a> {
    status: &'static str,
    summary: &'a str,
}

enum Sample {
    Loading,
    Success(String, Instant),
    Failed,
}

impl Sample {
    fn reading(&self, max_age: Duration) -> Reading<'_> {
        match self {
            Self::Loading => Reading {
                status: "loading",
                summary: "",
            },
            Self::Success(summary, at) if at.elapsed() < max_age => Reading {
                status: "ok",
                summary,
            },
            _ => Reading {
                status: "error",
                summary: "Unavailable",
            },
        }
    }
}

struct Engine {
    samples: Arc<Mutex<BTreeMap<String, Sample>>>,
    max_age: Duration,
    // Dropping the last router aborts all outstanding polls.
    workers: JoinSet<()>,
}

impl Engine {
    fn new<F, Fut>(ids: Vec<String>, interval: Duration, fetch: F) -> Self
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<String, String>> + Send + 'static,
    {
        assert!(!interval.is_zero());
        let samples = ids.into_iter().map(|id| (id, Sample::Loading)).collect();
        let mut engine = Self {
            samples: Arc::new(Mutex::new(samples)),
            max_age: interval.saturating_mul(2),
            workers: JoinSet::new(),
        };
        let fetch = Arc::new(fetch);
        let limit = interval.min(Duration::from_secs(10));
        for id in engine.samples.lock().unwrap().keys() {
            let id = id.clone();
            let samples = engine.samples.clone();
            let fetch = fetch.clone();
            engine.workers.spawn(async move {
                let mut ticks = tokio::time::interval(interval);
                ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
                loop {
                    ticks.tick().await;
                    let sample = match timeout(limit, fetch(id.clone())).await {
                        Ok(Ok(summary)) => Sample::Success(summary, Instant::now()),
                        _ => Sample::Failed,
                    };
                    *samples.lock().unwrap().get_mut(&id).unwrap() = sample;
                }
            });
        }
        engine
    }

    fn snapshot(&self) -> axum::response::Response {
        use axum::response::IntoResponse;

        let samples = self.samples.lock().unwrap();
        let readings: BTreeMap<_, _> = samples
            .iter()
            .map(|(id, sample)| (id, sample.reading(self.max_age)))
            .collect();
        Json(readings).into_response()
    }
}

pub fn start<F, Fut>(ids: Vec<String>, interval: Duration, fetch: F) -> Router
where
    F: Fn(String) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<String, String>> + Send + 'static,
{
    Router::new()
        .route(
            "/live",
            get(async |State(engine): State<Arc<Engine>>| engine.snapshot()),
        )
        .with_state(Arc::new(Engine::new(ids, interval, fetch)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use tokio::sync::mpsc;

    async fn snapshot(engine: &Engine) -> Value {
        let body = axum::body::to_bytes(engine.snapshot().into_body(), 4096)
            .await
            .unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn shares_one_poll_per_unique_id_across_reads() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Engine::new(
            vec!["a".into(), "b".into(), "a".into()],
            Duration::from_secs(60),
            move |id| {
                tx.send(id.clone()).unwrap();
                async move { Ok(id) }
            },
        );
        assert_eq!(
            snapshot(&engine).await["a"],
            json!({"status":"loading","summary":""})
        );
        let mut ids = [rx.recv().await.unwrap(), rx.recv().await.unwrap()];
        ids.sort();
        assert_eq!(ids, ["a", "b"]);
        for _ in 0..20 {
            assert_eq!(
                snapshot(&engine).await,
                json!({
                    "a":{"status":"ok","summary":"a"},
                    "b":{"status":"ok","summary":"b"}
                })
            );
        }
        tokio::task::yield_now().await;
        assert!(rx.is_empty());
        drop(engine);
        assert!(rx.recv().await.is_none());
    }

    #[tokio::test]
    async fn clears_failed_and_timed_out_samples_then_recovers() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let engine = Engine::new(vec!["a".into()], Duration::from_millis(30), move |_| {
            let (reply, response) = tokio::sync::oneshot::channel();
            tx.send(reply).unwrap();
            async move { response.await.unwrap() }
        });
        timeout(Duration::from_secs(3), async {
            rx.recv().await.unwrap().send(Ok("old".into())).unwrap();
            let second = rx.recv().await.unwrap();
            assert_eq!(snapshot(&engine).await["a"]["summary"], "old");
            second.send(Err("secret".into())).unwrap();
            let stalled = rx.recv().await.unwrap();
            let error = json!({"status":"error","summary":"Unavailable"});
            assert_eq!(snapshot(&engine).await["a"], error);
            let next = rx.recv().await.unwrap();
            assert!(stalled.is_closed());
            assert_eq!(snapshot(&engine).await["a"], error);
            next.send(Ok("new".into())).unwrap();
            let _pending = rx.recv().await.unwrap();
            assert_eq!(
                snapshot(&engine).await["a"],
                json!({"status":"ok","summary":"new"})
            );
        })
        .await
        .unwrap();
    }

    #[test]
    fn expired_success_is_unavailable() {
        let sample = Sample::Success("old".into(), Instant::now() - Duration::from_secs(2));
        let reading = sample.reading(Duration::from_secs(1));
        assert_eq!(reading.status, "error");
        assert_eq!(reading.summary, "Unavailable");
    }
}
