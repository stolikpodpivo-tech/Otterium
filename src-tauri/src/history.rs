use crate::model::HistoryEntry;
use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

pub fn open(dir: &Path) -> Result<Connection, String> {
    let conn = Connection::open(dir.join("history.db")).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         CREATE TABLE IF NOT EXISTS visits (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            url TEXT NOT NULL,
            title TEXT NOT NULL DEFAULT '',
            visited_at TEXT NOT NULL,
            ts INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_visits_ts ON visits(ts DESC);
         CREATE INDEX IF NOT EXISTS idx_visits_url ON visits(url);",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

/// Adds a visit but coalesces repeated loads of the same page within 90 seconds.
pub fn record(conn: &Mutex<Connection>, url: &str, title: &str) {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return;
    }
    let title = if title.trim().is_empty() {
        crate::model::pretty_host(url)
    } else {
        title.trim().to_string()
    };
    let now = Utc::now();
    let ts = now.timestamp();
    let iso = now.to_rfc3339_opts(SecondsFormat::Secs, true);

    let Ok(conn) = conn.lock() else {
        return;
    };

    let last: Option<(i64, String, i64)> = conn
        .query_row(
            "SELECT id, url, ts FROM visits ORDER BY ts DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .ok();

    if let Some((id, last_url, last_ts)) = last {
        if last_url == url && ts - last_ts < 90 {
            let _ = conn.execute(
                "UPDATE visits SET title = ?1, visited_at = ?2, ts = ?3 WHERE id = ?4",
                params![title, iso, ts, id],
            );
            return;
        }
    }

    let _ = conn.execute(
        "INSERT INTO visits (url, title, visited_at, ts) VALUES (?1, ?2, ?3, ?4)",
        params![url, title, iso, ts],
    );
    // Trimming scans the table, so do it only now and then.
    if conn.last_insert_rowid() % 250 == 0 {
        let _ = conn.execute(
            "DELETE FROM visits WHERE id NOT IN (SELECT id FROM visits ORDER BY ts DESC LIMIT 20000)",
            [],
        );
    }
}

/// The page title usually arrives after the load finished: update the most
/// recent visit of that URL.
pub fn retitle(conn: &Mutex<Connection>, url: &str, title: &str) {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return;
    }
    let title = title.trim();
    if title.is_empty() {
        return;
    }
    if let Ok(conn) = conn.lock() {
        let _ = conn.execute(
            "UPDATE visits SET title = ?1 WHERE id = (SELECT id FROM visits WHERE url = ?2 ORDER BY ts DESC LIMIT 1)",
            params![title, url],
        );
    }
}

pub fn list(conn: &Mutex<Connection>, query: Option<String>, limit: Option<u32>) -> Vec<HistoryEntry> {
    let Ok(conn) = conn.lock() else {
        return Vec::new();
    };
    let limit = limit.unwrap_or(200).clamp(1, 500);
    let q = query.unwrap_or_default().trim().to_string();
    let mut out = Vec::new();

    if q.is_empty() {
        let Ok(mut stmt) =
            conn.prepare("SELECT id, url, title, visited_at FROM visits ORDER BY ts DESC LIMIT ?1")
        else {
            return out;
        };
        let rows = stmt.query_map(params![limit], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                visited_at: row.get(3)?,
            })
        });
        if let Ok(rows) = rows {
            out.extend(rows.flatten());
        }
    } else {
        let pattern = format!("%{q}%");
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, url, title, visited_at FROM visits
             WHERE url LIKE ?1 OR title LIKE ?1
             ORDER BY ts DESC LIMIT ?2",
        ) else {
            return out;
        };
        let rows = stmt.query_map(params![pattern, limit], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                visited_at: row.get(3)?,
            })
        });
        if let Ok(rows) = rows {
            out.extend(rows.flatten());
        }
    }
    out
}

pub fn clear(conn: &Mutex<Connection>) {
    if let Ok(conn) = conn.lock() {
        let _ = conn.execute("DELETE FROM visits", []);
        let _ = conn.execute("DELETE FROM sqlite_sequence WHERE name = 'visits'", []);
    }
}

pub fn delete(conn: &Mutex<Connection>, id: i64) {
    if let Ok(conn) = conn.lock() {
        let _ = conn.execute("DELETE FROM visits WHERE id = ?1", params![id]);
    }
}
