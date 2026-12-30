use super::Sample;
use rusqlite::{Connection, OptionalExtension, Result as SqlResult, params};
use serde_json::{Value, json};
use std::path::Path;

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

pub struct History(Connection);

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
        Ok(Self(db))
    }

    pub fn record(&mut self, id: &str, s: &Sample) -> Result<(), String> {
        self.insert(id, s).map_err(error)
    }

    fn insert(&mut self, id: &str, s: &Sample) -> SqlResult<()> {
        let tx = self.0.transaction()?;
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
        tx.execute("DELETE FROM samples WHERE time < ?", [s.time - 7 * DAY])?;
        tx.execute(
            "DELETE FROM hourly WHERE hour < ?",
            [s.time.div_euclid(HOUR) - 90 * 24],
        )?;
        tx.execute("DELETE FROM incidents WHERE end < ?", [s.time - 90 * DAY])?;
        tx.commit()
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let tx = self.0.transaction().map_err(error)?;
        for table in ["samples", "hourly", "incidents"] {
            tx.execute(&format!("DELETE FROM {table} WHERE id=?"), [id])
                .map_err(error)?;
        }
        tx.commit().map_err(error)
    }

    pub fn summary(&self, id: &str, now: i64) -> Result<Value, String> {
        self.read(id, now).map_err(error)
    }

    fn read(&self, id: &str, now: i64) -> SqlResult<Value> {
        let mut recent = self.0.prepare_cached(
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

        let mut outages = self.0.prepare_cached(
            "SELECT start,end,message FROM incidents WHERE id=? AND start<=? AND (end IS NULL OR end>=?)
             ORDER BY start DESC,(end IS NULL) DESC,recovery DESC LIMIT 60",
        )?;
        let incidents = outages
            .query_map(params![id, now, now - 90 * DAY], |row| {
                let end: Option<i64> = row.get(1)?;
                Ok(json!({
                    "start": row.get::<_, i64>(0)?,
                    "end": end.filter(|t| *t <= now),
                    "message": row.get::<_, String>(2)?,
                }))
            })?
            .collect::<SqlResult<Vec<_>>>()?;
        let uptime24 = self.uptime(id, now - DAY, now)?;
        let uptime30 = self.uptime(id, now - 30 * DAY, now)?;
        Ok(
            json!({ "history":history, "uptime24":uptime24, "uptime30":uptime30, "incidents":incidents }),
        )
    }

    fn uptime(&self, id: &str, since: i64, now: i64) -> SqlResult<Option<f64>> {
        // Use raw checks for recent partial hours. Only the oldest 30-day bucket needs interpolation.
        self.0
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
            let n: i64 =
                db.0.query_row(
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
}
