use super::Sample;
use rusqlite::{Connection, OptionalExtension, Result as SqlResult, params};
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, sync::Arc};

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

pub struct History {
    db: Connection,
    cache: Cache,
}

pub struct Summary {
    pub series: Arc<Series>,
    pub uptime24: Option<f64>,
    pub uptime30: Option<f64>,
}

#[derive(Default)]
struct Cache {
    rows: HashMap<String, Arc<Series>>,
    version: i64,
    bytes: usize,
    purged_at: i64,
}

pub struct Series {
    from: i64,
    until: i64,
    pub statuses: Vec<String>,
    pub outages: Vec<Value>,
    pub history: Box<RawValue>,
    pub incidents: Box<RawValue>,
}

impl Series {
    fn bytes(&self) -> usize {
        self.history.get().len() + self.incidents.get().len()
    }
}

impl Cache {
    fn forget(&mut self, id: &str) {
        if let Some(old) = self.rows.remove(id) {
            self.bytes -= old.bytes();
        }
    }
}

fn error(e: rusqlite::Error) -> String {
    e.to_string()
}

impl History {
    pub fn open(path: &Path) -> Result<Self, String> {
        let db = Connection::open(path).map_err(error)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS samples (
                 seq INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT, time INTEGER, status TEXT, latency INTEGER, message TEXT
             );
             CREATE INDEX IF NOT EXISTS samples_monitor ON samples(id,time);
             CREATE INDEX IF NOT EXISTS samples_expiry ON samples(time);
             CREATE INDEX IF NOT EXISTS samples_state ON samples(id,status,time);
             CREATE TABLE IF NOT EXISTS hourly (
                 id TEXT, hour INTEGER, status TEXT, n INTEGER, first INTEGER, last INTEGER,
                 PRIMARY KEY(id,hour,status)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS hourly_expiry ON hourly(hour);
             CREATE TABLE IF NOT EXISTS incidents (
                 id TEXT, start INTEGER, message TEXT, end INTEGER, recovery INTEGER,
                 PRIMARY KEY(id,recovery)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS incidents_monitor ON incidents(id,start,(end IS NULL),recovery);
             CREATE INDEX IF NOT EXISTS incidents_expiry ON incidents(end);",
        ).map_err(error)?;
        Ok(Self {
            db,
            cache: Cache::default(),
        })
    }

    pub fn record(&mut self, id: &str, s: &Sample) -> Result<(), String> {
        self.insert(id, s).map_err(error)?;
        self.cache.forget(id);
        Ok(())
    }

    fn insert(&mut self, id: &str, s: &Sample) -> SqlResult<()> {
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO samples(id,time,status,latency,message) VALUES(?,?,?,?,?)",
            params![id, s.time, s.status, s.latency, s.message],
        )?;
        if matches!(s.status.as_str(), "up" | "down") {
            let seq = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO hourly VALUES(?1,?2,?3,1,?4,?4)
                 ON CONFLICT(id,hour,status) DO UPDATE SET
                 n=n+1, first=min(first,excluded.first), last=max(last,excluded.last)",
                params![id, s.time.div_euclid(HOUR), s.status, s.time],
            )?;
            update_incidents(&tx, id, s, seq)?;
        }
        let samples = tx.execute("DELETE FROM samples WHERE time < ?", [s.time - 7 * DAY])?;
        tx.execute(
            "DELETE FROM hourly WHERE hour < ?",
            [s.time.div_euclid(HOUR) - 90 * 24],
        )?;
        let incidents = tx.execute("DELETE FROM incidents WHERE end < ?", [s.time - 90 * DAY])?;
        tx.commit()?;
        if samples + incidents > 0 {
            self.cache.purged_at = self.cache.purged_at.max(s.time);
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let tx = self.db.transaction().map_err(error)?;
        for table in ["samples", "hourly", "incidents"] {
            tx.execute(&format!("DELETE FROM {table} WHERE id=?"), [id])
                .map_err(error)?;
        }
        tx.commit().map_err(error)?;
        self.cache.forget(id);
        Ok(())
    }

    pub fn refresh(&mut self) -> Result<(), String> {
        let version = self
            .db
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .map_err(error)?;
        if self.cache.version != version {
            self.cache = Cache {
                version,
                ..Cache::default()
            };
        }
        Ok(())
    }

    pub fn snapshot(&mut self, id: &str, now: i64) -> Result<Summary, String> {
        // The partial 30-day bucket can change every second without a write.
        Ok(Summary {
            uptime24: self.uptime(id, now - DAY, now).map_err(error)?,
            uptime30: self.uptime(id, now - 30 * DAY, now).map_err(error)?,
            series: self.series(id, now)?,
        })
    }

    pub fn bars(&mut self, id: &str, now: i64) -> Result<(Option<f64>, Vec<String>), String> {
        let uptime = self.uptime(id, now - DAY, now).map_err(error)?;
        if let Some(row) = self.cached_series(id, now) {
            return Ok((uptime, row.statuses.clone()));
        }
        let mut recent = self
            .db
            .prepare_cached(
                "SELECT status FROM samples WHERE id=? AND time BETWEEN ? AND ?
             ORDER BY time DESC,seq DESC LIMIT 60",
            )
            .map_err(error)?;
        let mut statuses = recent
            .query_map(params![id, now - 7 * DAY, now], |row| row.get(0))
            .map_err(error)?
            .collect::<SqlResult<Vec<String>>>()
            .map_err(error)?;
        statuses.reverse();
        Ok((uptime, statuses))
    }

    fn cached_series(&mut self, id: &str, now: i64) -> Option<&Arc<Series>> {
        // After a clock rollback, another monitor's retention sweep can affect this window.
        if now < self.cache.purged_at {
            self.cache.rows.clear();
            self.cache.bytes = 0;
            self.cache.purged_at = 0;
        }
        self.cache
            .rows
            .get(id)
            .filter(|row| (row.from..row.until).contains(&now))
    }

    fn series(&mut self, id: &str, now: i64) -> Result<Arc<Series>, String> {
        if let Some(row) = self.cached_series(id, now) {
            return Ok(row.clone());
        }
        self.cache.forget(id);
        let (history, incidents, until) = self.read(id, now).map_err(error)?;
        let row = Arc::new(Series {
            from: now,
            until,
            statuses: history.iter().map(|s| s.status.clone()).collect(),
            outages: incidents
                .iter()
                .map(|i| json!({"start":i["start"],"end":i["end"]}))
                .collect(),
            history: to_raw_value(&json!(history)).map_err(|e| e.to_string())?,
            incidents: to_raw_value(&incidents).map_err(|e| e.to_string())?,
        });
        if self.cache.bytes + row.bytes() <= 512 * 1024 && self.cache.rows.len() < 256 {
            self.cache.bytes += row.bytes();
            self.cache.rows.insert(id.into(), row.clone());
        }
        Ok(row)
    }

    fn read(&self, id: &str, now: i64) -> SqlResult<(Vec<Sample>, Vec<Value>, i64)> {
        let mut until = self
            .db
            .prepare_cached(
                "SELECT min(t) FROM (
                SELECT min(time) t FROM samples WHERE id=?1 AND time>?2
                UNION ALL SELECT min(start) FROM incidents WHERE id=?1 AND start>?2
            )",
            )?
            .query_row(params![id, now], |row| row.get::<_, Option<i64>>(0))?
            .unwrap_or(i64::MAX);
        let mut recent = self.db.prepare_cached(
            "SELECT time,status,latency,message FROM samples WHERE id=? AND time BETWEEN ? AND ?
             ORDER BY time DESC,seq DESC LIMIT 60",
        )?;
        let mut history = recent
            .query_map(params![id, now - 7 * DAY, now], |row| {
                Ok(Sample {
                    time: row.get(0)?,
                    status: row.get(1)?,
                    latency: row.get(2)?,
                    message: row.get(3)?,
                })
            })?
            .collect::<SqlResult<Vec<_>>>()?;
        history.reverse();
        if let Some(first) = history.first() {
            until = until.min(first.time.saturating_add(7 * DAY + 1));
        }

        let mut outages = self.db.prepare_cached(
            "SELECT start,end,message FROM incidents WHERE id=? AND start<=? AND (end IS NULL OR end>=?)
             ORDER BY start DESC,(end IS NULL) DESC,recovery DESC LIMIT 60",
        )?;
        let incidents = outages
            .query_map(params![id, now, now - 90 * DAY], |row| {
                let end: Option<i64> = row.get(1)?;
                if let Some(t) = end {
                    until = until.min(if t > now {
                        t
                    } else {
                        t.saturating_add(90 * DAY + 1)
                    });
                }
                Ok(json!({
                    "start": row.get::<_, i64>(0)?,
                    "end": end.filter(|t| *t <= now),
                    "message": row.get::<_, String>(2)?,
                }))
            })?
            .collect::<SqlResult<Vec<_>>>()?;
        Ok((history, incidents, until))
    }

    #[cfg(test)]
    fn summary(&mut self, id: &str, now: i64) -> Result<Value, String> {
        let Summary {
            series,
            uptime24,
            uptime30,
        } = self.snapshot(id, now)?;
        Ok(
            json!({"history":series.history,"incidents":series.incidents,"uptime24":uptime24,"uptime30":uptime30}),
        )
    }

    fn uptime(&self, id: &str, since: i64, now: i64) -> SqlResult<Option<f64>> {
        // Use raw checks for recent partial hours. Only the oldest 30-day bucket needs interpolation.
        self.db
            .prepare_cached(
                "WITH counts AS (
                SELECT status, CASE
                    WHEN first>=?2 AND last<=?3 THEN n
                    WHEN hour>=?4 THEN (
                        SELECT count(*) FROM samples s WHERE s.id=?1 AND s.status=h.status
                        AND s.time BETWEEN max(?2,h.first) AND min(?3,h.last)
                    )
                    ELSE 1.0 + (n-1.0)*(last-?2)/(last-first)
                END AS checks
                FROM hourly h WHERE id=?1 AND hour BETWEEN ?5 AND ?6 AND last>=?2 AND first<=?3
             )
             SELECT 100.0 * total(checks) FILTER (WHERE status='up') / total(checks) FROM counts",
            )?
            .query_row(
                params![
                    id,
                    since,
                    now,
                    (now - 7 * DAY).div_euclid(HOUR),
                    since.div_euclid(HOUR),
                    now.div_euclid(HOUR)
                ],
                |r| r.get(0),
            )
    }
}

// The first successful check after a failure identifies its incident. Zero means still open.
fn update_incidents(db: &Connection, id: &str, s: &Sample, seq: i64) -> SqlResult<()> {
    let mut next = db.prepare_cached(
        "SELECT seq,time FROM samples WHERE id=? AND status='up' AND time>? ORDER BY time,seq LIMIT 1",
    )?;
    let (recovery, end) = next
        .query_row(params![id, s.time], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
        })
        .optional()?
        .unwrap_or((0, None));
    if s.status == "down" {
        db.execute(
            "INSERT INTO incidents VALUES(?,?,?,?,?)
             ON CONFLICT(id,recovery) DO UPDATE SET start=excluded.start,message=excluded.message
             WHERE excluded.start<start",
            params![id, s.time, s.message, end, recovery],
        )?;
    } else if db.execute(
        "UPDATE incidents SET end=?,recovery=? WHERE id=? AND recovery=? AND start<=?",
        params![s.time, seq, id, recovery, s.time],
    )? > 0
    {
        // A late success can split an outage into two.
        db.execute(
            "INSERT INTO incidents SELECT id,time,message,?3,?4 FROM samples
             WHERE id=?1 AND status='down' AND time>?2 AND (?3 IS NULL OR (time,seq)<(?3,?4))
             ORDER BY time,seq LIMIT 1",
            params![id, s.time, end, recovery],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> History {
        History::open(Path::new(":memory:")).unwrap()
    }

    fn sample(time: i64, status: &str) -> Sample {
        Sample {
            time,
            status: status.into(),
            latency: 42,
            message: format!("check {time}"),
        }
    }

    #[test]
    fn bars_match_detail_before_and_after_caching() {
        let mut db = memory();
        for i in 0..75 {
            db.record("a", &sample(i / 2, if i % 3 == 0 { "down" } else { "up" }))
                .unwrap();
        }
        for now in [30, 40, 7 * DAY + 25, 8 * DAY] {
            let bars = db.bars("a", now).unwrap();
            let detail = db.snapshot("a", now).unwrap();
            assert_eq!(bars, (detail.uptime24, detail.series.statuses.clone()));
            assert_eq!(db.bars("a", now).unwrap(), bars);
        }
    }

    #[test]
    fn history_is_bounded_and_removal_is_isolated() {
        let mut db = memory();
        let empty = json!({"history":[],"incidents":[],"uptime24":null,"uptime30":null});
        assert_eq!(db.summary("a", 100).unwrap(), empty);
        for t in 0..70 {
            db.record("a", &sample(t, "down")).unwrap();
        }
        db.record("b", &sample(70, "up")).unwrap();
        let a = db.summary("a", 100).unwrap();
        assert_eq!(a["history"].as_array().unwrap().len(), 60);
        assert_eq!(a["history"][0], json!(sample(10, "down")));
        assert_eq!(a["history"][59], json!(sample(69, "down")));
        assert_eq!(a["uptime24"], 0.0);
        db.remove("a").unwrap();
        assert_eq!(db.summary("a", 100).unwrap(), empty);
        assert_eq!(db.summary("b", 100).unwrap()["uptime30"], 100.0);
    }

    #[test]
    fn only_confirmed_checks_affect_availability() {
        let mut db = memory();
        for status in ["pending", "paused", "maintenance", "unknown"] {
            db.record("a", &sample(1, status)).unwrap();
        }
        assert_eq!(db.summary("a", 1).unwrap()["uptime24"], Value::Null);
        for status in ["down", "pending", "maintenance", "down", "up", "down"] {
            db.record("a", &sample(2, status)).unwrap();
        }
        let a = db.summary("a", 2).unwrap();
        assert_eq!(a["uptime24"], 25.0);
        assert_eq!(
            a["incidents"],
            json!([
                {"start":2,"end":null,"message":"check 2"},
                {"start":2,"end":2,"message":"check 2"}
            ])
        );
    }

    #[test]
    fn late_results_split_and_extend_incidents() {
        let mut db = memory();
        for (t, status) in [
            (2, "down"),
            (6, "down"),
            (7, "up"),
            (4, "up"),
            (1, "down"),
            (3, "down"),
            (8, "down"),
        ] {
            db.record("a", &sample(t, status)).unwrap();
        }
        assert_eq!(
            db.summary("a", 8).unwrap()["incidents"],
            json!([
                {"start":8,"end":null,"message":"check 8"},
                {"start":6,"end":7,"message":"check 6"},
                {"start":1,"end":4,"message":"check 1"}
            ])
        );
    }

    #[test]
    fn rolling_windows_use_partial_hours_and_survive_raw_expiry() {
        let mut db = memory();
        let now = 31 * DAY + 100;
        for (t, status) in [
            (DAY, "up"),
            (DAY + 100, "up"),
            (DAY + 200, "up"),
            (now - DAY - 1, "down"),
            (now - DAY, "down"),
            (now, "up"),
            (now + 1, "up"),
        ] {
            db.record("a", &sample(t, status)).unwrap();
        }
        let a = db.summary("a", now).unwrap();
        assert_eq!(a["uptime24"], 50.0);
        assert_eq!(a["uptime30"], 60.0);
        assert_eq!(a["history"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn retention_expires_inactive_monitors_but_preserves_open_incidents() {
        let mut db = memory();
        db.record("a", &sample(1, "down")).unwrap();
        db.record("a", &sample(2, "up")).unwrap();
        db.record("a", &sample(3, "down")).unwrap();
        db.record("b", &sample(91 * DAY, "up")).unwrap();
        for table in ["samples", "hourly"] {
            let n: i64 = db
                .db
                .query_row(
                    &format!("SELECT count(*) FROM {table} WHERE id='a'"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 0);
        }
        db.record("a", &sample(92 * DAY, "up")).unwrap();
        assert_eq!(
            db.summary("a", 92 * DAY).unwrap()["incidents"],
            json!([
                {"start":3,"end":92*DAY,"message":"check 3"}
            ])
        );
    }

    #[test]
    fn recovery_ids_survive_raw_cleanup_and_monitor_removal() {
        let mut db = memory();
        for t in [0, 10 * DAY] {
            db.record("a", &sample(t, "down")).unwrap();
            db.record("a", &sample(t + 1, "up")).unwrap();
            db.record("b", &sample(t + 8 * DAY, "up")).unwrap();
            db.remove("b").unwrap();
        }
        assert_eq!(
            db.summary("a", 18 * DAY).unwrap()["incidents"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
    #[test]
    fn reuse_tracks_visibility_and_inclusive_retention() {
        let mut db = memory();
        db.record("a", &sample(10, "down")).unwrap();
        db.record("a", &sample(15, "up")).unwrap();
        let empty = db.summary("a", 9).unwrap();
        assert_eq!(empty["history"], json!([]));
        let open = db.summary("a", 10).unwrap();
        assert_eq!(open["incidents"][0]["end"], Value::Null);
        assert_eq!(db.summary("a", 14).unwrap(), open);
        assert_eq!(db.summary("a", 15).unwrap()["incidents"][0]["end"], 15);
        assert_eq!(db.summary("a", 9).unwrap(), empty);
        for (key, edge) in [("history", 7 * DAY + 15), ("incidents", 90 * DAY + 15)] {
            assert_ne!(db.summary("a", edge).unwrap()[key], json!([]));
            assert_eq!(db.summary("a", edge + 1).unwrap()[key], json!([]));
        }
    }

    #[test]
    fn only_changed_series_reload_and_retention_survives_rollback() {
        let mut db = memory();
        db.record("a", &sample(1, "down")).unwrap();
        db.record("a", &sample(2, "up")).unwrap();
        let a = db.snapshot("a", DAY + 1).unwrap();
        db.record("b", &sample(DAY + 2, "up")).unwrap();
        let next = db.snapshot("a", DAY + 2).unwrap();
        assert!(Arc::ptr_eq(&a.series, &next.series));
        assert_eq!((a.uptime24, next.uptime24), (Some(50.), Some(100.)));
        db.record("b", &sample(91 * DAY, "up")).unwrap();
        let rolled_back = db.summary("a", DAY + 2).unwrap();
        assert_eq!(rolled_back["history"], json!([]));
        assert_eq!(rolled_back["incidents"], json!([]));
    }

    #[test]
    fn external_commits_invalidate_cached_data_and_errors_propagate() {
        let path = std::env::temp_dir().join(super::super::token().unwrap());
        let mut db = History::open(&path).unwrap();
        db.refresh().unwrap();
        db.summary("a", 1).unwrap();
        let mut other = History::open(&path).unwrap();
        other.record("a", &sample(1, "up")).unwrap();
        db.refresh().unwrap();
        assert_eq!(
            db.summary("a", 1).unwrap()["history"][0],
            json!(sample(1, "up"))
        );
        other.db.execute_batch("DROP TABLE incidents").unwrap();
        db.refresh().unwrap();
        assert!(db.summary("a", 1).is_err());
        drop(other);
        drop(db);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn over_budget_series_still_respond_without_retention() {
        let mut db = memory();
        let mut large = sample(1, "up");
        large.message = "x".repeat(512 * 1024);
        db.record("a", &large).unwrap();
        assert_eq!(db.summary("a", 1).unwrap()["history"][0], json!(large));
        assert!(db.cache.rows.is_empty());
    }
}
