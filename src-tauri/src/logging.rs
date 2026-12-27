//! Structured application logging (backend side).
//!
//! Design:
//! - Levels follow the standard syslog severities (RFC 5424 §6.2.1):
//!   0 emerg, 1 alert, 2 crit, 3 error, 4 warn, 5 notice, 6 info, 7 debug.
//!   The JSONL `severity` field carries the numeric value plus the canonical
//!   name in `level`, so the export maps 1:1 onto syslog and common log
//!   shippers (Pino, Serilog, Bunyan, Android logcat).
//! - Every record is a single-line JSON object (JSON Lines, RFC 7464
//!   `application/json-seq` style without the RS prefix) with a fixed
//!   envelope:
//!   `{ "ts": "2026-12-27T..Z", "tsMs": 1766..., "level": "error",
//!      "severity": 3, "source": "rust", "target": "lips::engine",
//!      "message": "...", "sessionId": "...", "context": { ... } }`
//! - Records are stored in the `app_logs` SQLite table (ring buffer, capped
//!   rows) and mirrored to rotating files under `<app_data_dir>/logs/`.
//!   The frontend and the Android service write to the same table, so one
//!   export contains the whole process timeline.
//! - Never log secrets or full book text; log ids, sizes, counts, errors.

use std::{
    collections::BTreeMap,
    fmt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicI64, Ordering},
        Mutex, OnceLock,
    },
};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

pub const MAX_ROWS: i64 = 5000;
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;
const MAX_BACKUPS: usize = 3;
const MAX_MESSAGE_CHARS: usize = 4000;

/// Standard syslog severities (RFC 5424 §6.2.1), lowest number = most severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Emerg = 0,
    Alert = 1,
    Crit = 2,
    Error = 3,
    Warn = 4,
    Notice = 5,
    Info = 6,
    Debug = 7,
}

impl Level {
    pub fn from_str(value: &str) -> Level {
        match value.trim().to_ascii_lowercase().as_str() {
            "emerg" | "emergency" | "fatal" => Level::Emerg,
            "alert" => Level::Alert,
            "crit" | "critical" => Level::Crit,
            "error" | "err" | "e" => Level::Error,
            "warn" | "warning" | "w" => Level::Warn,
            "notice" => Level::Notice,
            "info" | "information" | "i" => Level::Info,
            "debug" | "trace" | "verbose" | "d" => Level::Debug,
            _ => Level::Info,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Emerg => "emerg",
            Level::Alert => "alert",
            Level::Crit => "crit",
            Level::Error => "error",
            Level::Warn => "warn",
            Level::Notice => "notice",
            Level::Info => "info",
            Level::Debug => "debug",
        }
    }

    pub fn severity(self) -> i64 {
        self as i64
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One log record as stored in the DB and exported as a JSONL line.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub id: i64,
    pub ts_ms: i64,
    pub level: String,
    pub severity: i64,
    pub source: String,
    pub target: String,
    pub message: String,
    pub context: Option<serde_json::Value>,
    pub session_id: String,
}

impl LogEntry {
    pub fn to_jsonl_line(&self) -> String {
        serde_json::json!({
            "ts": rfc3339(self.ts_ms),
            "tsMs": self.ts_ms,
            "level": self.level,
            "severity": self.severity,
            "source": self.source,
            "target": self.target,
            "message": self.message,
            "sessionId": self.session_id,
            "context": self.context,
        })
        .to_string()
    }
}

/// UTC timestamp in RFC 3339 (ISO 8601) with milliseconds.
pub fn rfc3339(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
        .unwrap_or_else(|| ms.to_string())
}

fn truncate_message(text: &str) -> String {
    if text.chars().count() <= MAX_MESSAGE_CHARS {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MAX_MESSAGE_CHARS).collect();
    out.push('…');
    out
}

/// Optional context: anything JSON-serialisable, flattened into a map.
pub fn context_value(value: serde_json::Value) -> Option<serde_json::Value> {
    match value {
        serde_json::Value::Null => None,
        other => Some(other),
    }
}

/// Minimal logger sink; global access through [`logger`].
pub struct AppLogger {
    inner: Mutex<Inner>,
    seq: AtomicI64,
    session_id: String,
}

struct Inner {
    db: Option<Connection>,
    db_path: Option<PathBuf>,
    log_dir: Option<PathBuf>,
    min_level: Level,
}

impl AppLogger {
    fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                db: None,
                db_path: None,
                log_dir: None,
                min_level: Level::Info,
            }),
            seq: AtomicI64::new(0),
            session_id: new_session_id(),
        }
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    /// Points the logger at the app data directory: creates `logs/`, opens
    /// the DB for log writes and applies the ring-buffer cap.
    pub fn configure(&self, data_dir: &Path, db_path: &Path) {
        let log_dir = data_dir.join("logs");
        let _ = std::fs::create_dir_all(&log_dir);
        let db = Connection::open(db_path).ok().map(|conn| {
            let _ = conn.busy_timeout(std::time::Duration::from_millis(3000));
            let _ = conn.execute_batch("PRAGMA journal_mode = WAL;");
            ensure_table(&conn);
            conn
        });
        if let Ok(mut inner) = self.inner.lock() {
            inner.db = db;
            inner.db_path = Some(db_path.to_path_buf());
            inner.log_dir = Some(log_dir);
        }
        self.write_file_raw("notice", "lips::logging", "logger configured", Some(serde_json::json!({
            "pid": std::process::id(),
            "sessionId": self.session_id,
            "dataDir": data_dir.to_string_lossy(),
        })));
    }

    pub fn set_min_level(&self, level: Level) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.min_level = level;
        }
    }

    pub fn min_level(&self) -> Level {
        self.inner
            .lock()
            .map(|inner| inner.min_level)
            .unwrap_or(Level::Info)
    }

    fn next_id(&self) -> i64 {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        (chrono::Utc::now().timestamp_millis() << 20) | (seq & 0xFFFFF)
    }

    /// Core write path: DB row + JSONL file line. Never panics, never fails.
    pub fn record(
        &self,
        level: Level,
        target: &str,
        message: &str,
        context: Option<serde_json::Value>,
    ) {
        {
            let inner = match self.inner.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if level > inner.min_level {
                return;
            }
        }
        let ts_ms = chrono::Utc::now().timestamp_millis();
        let message = truncate_message(message);
        let entry = LogEntry {
            id: self.next_id(),
            ts_ms,
            level: level.as_str().to_string(),
            severity: level.severity(),
            source: "rust".to_string(),
            target: target.to_string(),
            message: message.clone(),
            context: context_value(context.unwrap_or(serde_json::Value::Null)),
            session_id: self.session_id.clone(),
        };

        // Mirror to file (even if the DB is unavailable, the file is the
        // durable trace).
        self.append_file(&entry);

        let Ok(inner) = self.inner.lock() else { return };
        if let Some(conn) = &inner.db {
            let _ = insert_entry(conn, &entry);
            let _ = trim_to_cap(conn);
        }
    }

    fn write_file_raw(
        &self,
        level: &str,
        target: &str,
        message: &str,
        context: Option<serde_json::Value>,
    ) {
        let entry = LogEntry {
            id: self.next_id(),
            ts_ms: chrono::Utc::now().timestamp_millis(),
            level: level.to_string(),
            severity: Level::from_str(level).severity(),
            source: "rust".to_string(),
            target: target.to_string(),
            message: message.to_string(),
            context: context_value(context.unwrap_or(serde_json::Value::Null)),
            session_id: self.session_id.clone(),
        };
        self.append_file(&entry);
    }

    fn append_file(&self, entry: &LogEntry) {
        let log_dir = self.log_dir();
        let Some(dir) = log_dir else { return };
        let path = dir.join("lips.log");
        let line = format!("{}\n", entry.to_jsonl_line());
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut file| {
                use std::io::Write;
                file.write_all(line.as_bytes())
            });
        rotate_if_needed(&dir, &path);
    }

    pub fn db_path(&self) -> Option<PathBuf> {
        self.inner.lock().ok().and_then(|inner| inner.db_path.clone())
    }

    pub fn log_dir(&self) -> Option<PathBuf> {
        self.inner.lock().ok().and_then(|inner| inner.log_dir.clone())
    }

}

pub fn ensure_table(conn: &Connection) {
    let _ = conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app_logs (
            id         INTEGER PRIMARY KEY,
            ts_ms      INTEGER NOT NULL,
            level      TEXT NOT NULL,
            severity   INTEGER NOT NULL,
            source     TEXT NOT NULL,
            target     TEXT NOT NULL,
            message    TEXT NOT NULL,
            context    TEXT,
            session_id TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS idx_app_logs_ts ON app_logs(ts_ms);
        CREATE INDEX IF NOT EXISTS idx_app_logs_level ON app_logs(level, ts_ms);",
    );
}

pub fn insert_entry(conn: &Connection, entry: &LogEntry) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO app_logs (id, ts_ms, level, severity, source, target, message, context, session_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![
            entry.id,
            entry.ts_ms,
            entry.level,
            entry.severity,
            entry.source,
            entry.target,
            entry.message,
            entry.context.as_ref().map(|v| v.to_string()),
            entry.session_id,
        ],
    )?;
    Ok(())
}

pub fn trim_to_cap(conn: &Connection) -> rusqlite::Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM app_logs", [], |r| r.get(0))?;
    if count > MAX_ROWS {
        conn.execute(
            "DELETE FROM app_logs WHERE id IN (SELECT id FROM app_logs ORDER BY ts_ms ASC, id ASC LIMIT ?1)",
            [count - MAX_ROWS],
        )?;
    }
    Ok(())
}

fn rotate_if_needed(dir: &Path, path: &Path) {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size < MAX_FILE_BYTES {
        return;
    }
    // lips.log -> lips.log.1 -> ... -> lips.log.N
    for i in (1..MAX_BACKUPS).rev() {
        let from = dir.join(format!("lips.log.{i}"));
        let to = dir.join(format!("lips.log.{}", i + 1));
        if from.exists() {
            let _ = std::fs::rename(&from, &to);
        }
    }
    let oldest = dir.join(format!("lips.log.{MAX_BACKUPS}"));
    if oldest.exists() {
        let _ = std::fs::remove_file(&oldest);
    }
    let _ = std::fs::rename(path, dir.join("lips.log.1"));
}

fn new_session_id() -> String {
    let now = chrono::Utc::now().format("%Y%m%dT%H%M%S");
    let rand = uuid::Uuid::new_v4().simple().to_string();
    format!("{now}-{}", &rand[..8])
}

static GLOBAL: OnceLock<AppLogger> = OnceLock::new();

/// The process-wide logger.
pub fn logger() -> &'static AppLogger {
    GLOBAL.get_or_init(AppLogger::new)
}

/// Convenience free functions used across the backend.
pub fn debug(target: &str, message: &str) {
    logger().record(Level::Debug, target, message, None);
}
pub fn info(target: &str, message: &str) {
    logger().record(Level::Info, target, message, None);
}
pub fn warn(target: &str, message: &str) {
    logger().record(Level::Warn, target, message, None);
}
pub fn error(target: &str, message: &str) {
    logger().record(Level::Error, target, message, None);
}

/// Logs with structured context attached.
pub fn with_context(
    level: Level,
    target: &str,
    message: &str,
    context: serde_json::Value,
) {
    logger().record(level, target, message, Some(context));
}

// ---------------------------------------------------------------------------
// Queries + export
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LogQuery {
    /// Minimum level name (e.g. "warn" returns warn/error/crit/alert/emerg).
    pub level: Option<String>,
    /// Exact level names (e.g. ["error", "warn"]); takes precedence over `level`.
    pub levels: Option<Vec<String>>,
    pub source: Option<String>,
    pub search: Option<String>,
    /// Only rows with ts_ms >= since_ms.
    pub since_ms: Option<i64>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogPage {
    pub entries: Vec<LogEntry>,
    pub total: i64,
    pub levels: Vec<LevelCount>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LevelCount {
    pub level: String,
    pub count: i64,
}

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<LogEntry> {
    let context_raw: Option<String> = row.get(7)?;
    let context = context_raw.and_then(|raw| serde_json::from_str(&raw).ok());
    Ok(LogEntry {
        id: row.get(0)?,
        ts_ms: row.get(1)?,
        level: row.get(2)?,
        severity: row.get(3)?,
        source: row.get(4)?,
        target: row.get(5)?,
        message: row.get(6)?,
        context,
        session_id: row.get(8)?,
    })
}

/// Builds the WHERE clause + params for a query.
fn build_filter(query: &LogQuery) -> (String, Vec<rusqlite::types::Value>) {
    use rusqlite::types::Value as SqlValue;
    let mut clauses: Vec<String> = Vec::new();
    let mut params: Vec<SqlValue> = Vec::new();
    if let Some(levels) = &query.levels {
        if !levels.is_empty() {
            let mut placeholders = Vec::with_capacity(levels.len());
            for level in levels {
                params.push(SqlValue::Integer(Level::from_str(level).severity()));
                placeholders.push(format!("?{}", params.len()));
            }
            clauses.push(format!("severity IN ({})", placeholders.join(", ")));
        }
    } else if let Some(level) = &query.level {
        if !level.trim().is_empty() && level != "all" {
            let sev = Level::from_str(level).severity();
            params.push(SqlValue::Integer(sev));
            clauses.push(format!("severity <= ?{}", params.len()));
        }
    }
    if let Some(source) = &query.source {
        if !source.trim().is_empty() && source != "all" {
            params.push(SqlValue::Text(source.clone()));
            clauses.push(format!("source = ?{}", params.len()));
        }
    }
    if let Some(since) = query.since_ms {
        params.push(SqlValue::Integer(since));
        clauses.push(format!("ts_ms >= ?{}", params.len()));
    }
    if let Some(search) = &query.search {
        let needle = search.trim();
        if !needle.is_empty() {
            params.push(SqlValue::Text(format!("%{needle}%")));
            let n = params.len();
            clauses.push(format!("(message LIKE ?{n} OR target LIKE ?{n} OR context LIKE ?{n})"));
        }
    }
    let clause = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    (clause, params)
}

pub fn query_entries(conn: &Connection, query: &LogQuery) -> rusqlite::Result<Vec<LogEntry>> {
    ensure_table(conn);
    let (clause, mut params) = build_filter(query);
    let limit = query.limit.unwrap_or(200).clamp(1, 5000);
    let offset = query.offset.unwrap_or(0).max(0);
    params.push(rusqlite::types::Value::Integer(limit));
    let limit_pos = params.len();
    params.push(rusqlite::types::Value::Integer(offset));
    let offset_pos = params.len();
    let sql = format!(
        "SELECT id, ts_ms, level, severity, source, target, message, context, session_id
         FROM app_logs {clause}
         ORDER BY ts_ms DESC, id DESC LIMIT ?{limit_pos} OFFSET ?{offset_pos}"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), row_to_entry)?;
    rows.collect()
}

pub fn count_entries(conn: &Connection, query: &LogQuery) -> rusqlite::Result<i64> {
    let (clause, params) = build_filter(query);
    conn.query_row(
        &format!("SELECT COUNT(*) FROM app_logs {clause}"),
        rusqlite::params_from_iter(params.iter()),
        |r| r.get(0),
    )
}

pub fn level_counts(conn: &Connection) -> rusqlite::Result<Vec<LevelCount>> {
    ensure_table(conn);
    let mut stmt =
        conn.prepare("SELECT level, COUNT(*) FROM app_logs GROUP BY level ORDER BY COUNT(*) DESC")?;
    let rows = stmt.query_map([], |r| {
        Ok(LevelCount {
            level: r.get(0)?,
            count: r.get(1)?,
        })
    })?;
    rows.collect()
}

/// Parses the persisted min level setting ("debug", "info", ...).
pub fn min_level_from_setting(value: Option<&str>) -> Level {
    match value {
        Some(v) => Level::from_str(v),
        None => Level::Info,
    }
}

/// Builds the text of an export: JSONL (default, one JSON object per line)
/// or human-readable plain text. Ordered oldest → newest so the timeline
/// reads top to bottom.
pub fn render_export(entries: &[LogEntry], format: &str) -> String {
    let mut sorted: Vec<&LogEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.ts_ms.cmp(&b.ts_ms).then(a.id.cmp(&b.id)));
    if format.eq_ignore_ascii_case("text") || format.eq_ignore_ascii_case("txt") {
        let mut out = String::new();
        for entry in sorted {
            let ctx = entry
                .context
                .as_ref()
                .map(|v| format!(" {}", v))
                .unwrap_or_default();
            out.push_str(&format!(
                "{} [{}] {} ({}): {}{}\n",
                rfc3339(entry.ts_ms),
                entry.level.to_uppercase(),
                entry.target,
                entry.source,
                entry.message,
                ctx
            ));
        }
        out
    } else {
        let mut out = String::new();
        for entry in sorted {
            out.push_str(&entry.to_jsonl_line());
            out.push('\n');
        }
        out
    }
}

/// Environment summary included in an exported log bundle so traces can be
/// matched to a build and device.
pub fn environment_meta(app_version: &str) -> BTreeMap<String, serde_json::Value> {
    let mut meta = BTreeMap::new();
    meta.insert("app".into(), serde_json::json!("Lips"));
    meta.insert("appVersion".into(), serde_json::json!(app_version));
    meta.insert("platform".into(), serde_json::json!(std::env::consts::OS));
    meta.insert("arch".into(), serde_json::json!(std::env::consts::ARCH));
    meta.insert("pid".into(), serde_json::json!(std::process::id()));
    meta.insert("sessionId".into(), serde_json::json!(logger().session_id()));
    meta.insert("schemaVersion".into(), serde_json::json!(crate::commands::MIGRATION_VERSION));
    meta
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        ensure_table(&conn);
        conn
    }

    #[test]
    fn levels_map_to_syslog_severity() {
        assert_eq!(Level::Error.severity(), 3);
        assert_eq!(Level::Warn.severity(), 4);
        assert_eq!(Level::Info.severity(), 6);
        assert_eq!(Level::Debug.severity(), 7);
        assert!(Level::Error < Level::Info, "error is more severe than info");
    }

    #[test]
    fn parses_level_aliases() {
        assert_eq!(Level::from_str("ERROR"), Level::Error);
        assert_eq!(Level::from_str("warning"), Level::Warn);
        assert_eq!(Level::from_str("verbose"), Level::Debug);
        assert_eq!(Level::from_str("unknown"), Level::Info);
        assert_eq!(Level::from_str("fatal"), Level::Emerg);
    }

    #[test]
    fn rfc3339_formats_utc_ms() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(1_700_000_000_500), "2023-11-14T22:13:20.500Z");
    }

    #[test]
    fn jsonl_line_has_standard_envelope() {
        let entry = LogEntry {
            id: 1,
            ts_ms: 1_700_000_000_500,
            level: "error".into(),
            severity: 3,
            source: "rust".into(),
            target: "lips::engine".into(),
            message: "boom".into(),
            context: Some(serde_json::json!({ "engineId": "piper" })),
            session_id: "s1".into(),
        };
        let line = entry.to_jsonl_line();
        let parsed: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed["ts"], "2023-11-14T22:13:20.500Z");
        assert_eq!(parsed["level"], "error");
        assert_eq!(parsed["severity"], 3);
        assert_eq!(parsed["source"], "rust");
        assert_eq!(parsed["context"]["engineId"], "piper");
        assert!(!line.contains('\n'));
    }

    #[test]
    fn query_filters_by_level_source_and_search() {
        let conn = mem_db();
        let mk = |id: i64, level: Level, source: &str, message: &str| LogEntry {
            id,
            ts_ms: 1000 + id,
            level: level.as_str().into(),
            severity: level.severity(),
            source: source.into(),
            target: "t".into(),
            message: message.into(),
            context: None,
            session_id: "s".into(),
        };
        insert_entry(&conn, &mk(1, Level::Info, "rust", "started")).unwrap();
        insert_entry(&conn, &mk(2, Level::Error, "rust", "tts failed")).unwrap();
        insert_entry(&conn, &mk(3, Level::Debug, "frontend", "clicked button")).unwrap();
        insert_entry(&conn, &mk(4, Level::Warn, "android", "slow frame")).unwrap();

        let all = query_entries(&conn, &LogQuery::default()).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].id, 4, "newest first");

        let errors = query_entries(
            &conn,
            &LogQuery {
                level: Some("error".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(errors.iter().map(|e| e.id).collect::<Vec<_>>(), vec![2]);

        let warnings_up = query_entries(
            &conn,
            &LogQuery {
                level: Some("warn".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(warnings_up.iter().map(|e| e.id).collect::<Vec<_>>(), vec![4, 2]);

        let frontend = query_entries(
            &conn,
            &LogQuery {
                source: Some("frontend".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(frontend.len(), 1);

        let searched = query_entries(
            &conn,
            &LogQuery {
                search: Some("tts".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].id, 2);

        let counts = level_counts(&conn).unwrap();
        assert_eq!(counts.len(), 4);
        assert_eq!(count_entries(&conn, &LogQuery::default()).unwrap(), 4);
    }

    #[test]
    fn ring_buffer_caps_rows() {
        let conn = mem_db();
        for i in 0..(MAX_ROWS + 25) {
            insert_entry(
                &conn,
                &LogEntry {
                    id: i,
                    ts_ms: i,
                    level: "info".into(),
                    severity: 6,
                    source: "rust".into(),
                    target: "t".into(),
                    message: "x".into(),
                    context: None,
                    session_id: "s".into(),
                },
            )
            .unwrap();
        }
        trim_to_cap(&conn).unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM app_logs", [], |r| r.get(0)).unwrap();
        assert_eq!(count, MAX_ROWS);
        // The oldest rows were dropped.
        let min_id: i64 = conn.query_row("SELECT MIN(id) FROM app_logs", [], |r| r.get(0)).unwrap();
        assert_eq!(min_id, 25);
    }

    #[test]
    fn renders_jsonl_and_text_exports_oldest_first() {
        let entries = vec![
            LogEntry {
                id: 2,
                ts_ms: 2000,
                level: "error".into(),
                severity: 3,
                source: "rust".into(),
                target: "t".into(),
                message: "second".into(),
                context: None,
                session_id: "s".into(),
            },
            LogEntry {
                id: 1,
                ts_ms: 1000,
                level: "info".into(),
                severity: 6,
                source: "frontend".into(),
                target: "t".into(),
                message: "first".into(),
                context: Some(serde_json::json!({ "k": 1 })),
                session_id: "s".into(),
            },
        ];
        let jsonl = render_export(&entries, "jsonl");
        let lines: Vec<&str> = jsonl.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        let second: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(first["message"], "first");
        assert_eq!(second["message"], "second");

        let text = render_export(&entries, "text");
        let text_lines: Vec<&str> = text.lines().collect();
        assert!(text_lines[0].contains("INFO"));
        assert!(text_lines[0].contains("first"));
        assert!(text_lines[1].contains("ERROR"));
    }

    #[test]
    fn environment_meta_has_required_keys() {
        let meta = environment_meta("0.1.0");
        for key in ["app", "appVersion", "platform", "arch", "pid", "sessionId", "schemaVersion"] {
            assert!(meta.contains_key(key), "missing {key}");
        }
    }
}
