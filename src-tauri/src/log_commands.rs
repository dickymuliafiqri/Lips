//! Log commands: query the ring buffer, change the minimum level, clear it,
//! and export the log file (JSONL or plain text).
//!
//! The exported file is written to `<app_data_dir>/exports/logs/` and its
//! absolute path is returned so the user can share or copy it off the device.

use std::io::Write;
use std::path::PathBuf;

use tauri::State;

use crate::commands::Db;
use crate::logging::{self, LogEntry, LogPage, LogQuery, Level};

type CmdResult<T> = Result<T, String>;

/// One entry batched from the frontend (`src/lib/logger.ts`).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendLogEntry {
    pub ts_ms: Option<i64>,
    pub level: String,
    pub target: String,
    pub message: String,
    pub context: Option<serde_json::Value>,
    pub source: Option<String>,
}

/// Writes a batch of frontend log entries into the same store as the Rust
/// logs. Unknown levels fall back to info; the message is truncated and the
/// context stored as JSON.
#[tauri::command]
pub async fn log_frontend(entries: Vec<FrontendLogEntry>) -> CmdResult<usize> {
    let logger = logging::logger();
    let mut written = 0usize;
    for entry in entries {
        let level = Level::from_str(&entry.level);
        let mut context = entry.context;
        if let Some(obj) = context.as_mut().and_then(|v| v.as_object_mut()) {
            obj.insert("source".into(), serde_json::json!(entry.source.clone().unwrap_or_else(|| "frontend".into())));
            if let Some(ts) = entry.ts_ms {
                obj.insert("clientTsMs".into(), serde_json::json!(ts));
            }
        }
        logger.record(level, &entry.target, &entry.message, context);
        written += 1;
    }
    Ok(written)
}

/// One entry from the Android foreground service, forwarded over the JS
/// bridge (`window.LipsNative.log(...)`); Kotlin also writes its own file.
#[tauri::command]
pub async fn log_native(
    level: String,
    target: String,
    message: String,
    context: Option<serde_json::Value>,
) -> CmdResult<()> {
    logging::logger().record(Level::from_str(&level), &target, &message, context);
    Ok(())
}

/// Lists log entries (newest first) with filter support, total count and
/// per-level counts for the whole buffer.
#[tauri::command]
pub async fn list_logs(db: State<'_, Db>, query: Option<LogQuery>) -> CmdResult<LogPage> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let query = query.unwrap_or_default();
    logging::ensure_table(&conn);
    let entries = logging::query_entries(&conn, &query).map_err(|e| e.to_string())?;
    let total = logging::count_entries(&conn, &query).map_err(|e| e.to_string())?;
    let levels = logging::level_counts(&conn).map_err(|e| e.to_string())?;
    Ok(LogPage {
        entries,
        total,
        levels,
    })
}

/// Current minimum level written to the log (debug, info, warn, error, ...).
#[tauri::command]
pub async fn get_log_level() -> CmdResult<String> {
    Ok(logging::logger().min_level().as_str().to_string())
}

/// Changes the minimum level: entries less severe than this are dropped.
/// Persisted in the `settings` table under `log_level` so it survives restarts.
#[tauri::command]
pub async fn set_log_level(db: State<'_, Db>, level: String) -> CmdResult<String> {
    let parsed = Level::from_str(&level);
    logging::logger().set_min_level(parsed);
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('log_level', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [parsed.as_str()],
    )
    .map_err(|e| e.to_string())?;
    logging::with_context(
        Level::Notice,
        "lips::logging",
        "log level changed",
        serde_json::json!({ "level": parsed.as_str() }),
    );
    Ok(parsed.as_str().to_string())
}

/// Deletes every stored log row and the rotated log files.
#[tauri::command]
pub async fn clear_logs(db: State<'_, Db>) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    logging::ensure_table(&conn);
    conn.execute("DELETE FROM app_logs", [])
        .map_err(|e| e.to_string())?;
    drop(conn);
    if let Some(dir) = logging::logger().log_dir() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    logging::info("lips::logging", "logs cleared");
    Ok(())
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogExportResult {
    pub path: String,
    pub bytes: u64,
    pub entries: i64,
    pub format: String,
}

/// Exports the logs matching `query` to `<app_data_dir>/exports/logs/`.
/// `format` is `jsonl` (default, one JSON object per line) or `text`.
/// The file starts with a `# lips-log` environment header line in text mode;
/// in JSONL mode a separate `lips-log-meta.json` sits next to it so every
/// line of the `.jsonl` stays a valid log record.
#[tauri::command]
pub async fn export_logs(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    query: Option<LogQuery>,
    format: Option<String>,
) -> CmdResult<LogExportResult> {
    use tauri::Manager;
    let format = format.unwrap_or_else(|| "jsonl".to_string());
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    logging::ensure_table(&conn);
    let mut query = query.unwrap_or_default();
    query.limit = Some(5000);
    let entries: Vec<LogEntry> =
        logging::query_entries(&conn, &query).map_err(|e| e.to_string())?;
    drop(conn);

    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app data dir: {e}"))?;
    let log_dir = data_dir.join("exports").join("logs");
    std::fs::create_dir_all(&log_dir).map_err(|e| format!("create log export dir: {e}"))?;

    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let ext = if format.eq_ignore_ascii_case("text") || format.eq_ignore_ascii_case("txt") {
        "txt"
    } else {
        "jsonl"
    };
    let path: PathBuf = log_dir.join(format!("lips-log-{stamp}.{ext}"));
    let meta = logging::environment_meta(env!("CARGO_PKG_VERSION"));

    let mut file = std::fs::File::create(&path).map_err(|e| format!("create {}: {e}", path.display()))?;
    if ext == "txt" {
        writeln!(file, "# lips-log export").map_err(|e| e.to_string())?;
        for (key, value) in &meta {
            writeln!(file, "# {key}: {value}").map_err(|e| e.to_string())?;
        }
        writeln!(file, "# entries: {}", entries.len()).map_err(|e| e.to_string())?;
    } else {
        let meta_path = log_dir.join(format!("lips-log-{stamp}-meta.json"));
        std::fs::write(
            &meta_path,
            serde_json::to_string_pretty(&serde_json::json!({
                "meta": meta,
                "entries": entries.len(),
                "format": "jsonl (one JSON object per line, RFC 7464 style)",
            }))
            .unwrap_or_default(),
        )
        .map_err(|e| e.to_string())?;
    }
    let body = logging::render_export(&entries, &format);
    file.write_all(body.as_bytes()).map_err(|e| e.to_string())?;
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);

    logging::with_context(
        Level::Notice,
        "lips::logging",
        "logs exported",
        serde_json::json!({ "path": path.to_string_lossy(), "entries": entries.len(), "bytes": bytes }),
    );

    Ok(LogExportResult {
        path: path.to_string_lossy().to_string(),
        bytes,
        entries: entries.len() as i64,
        format: ext.to_string(),
    })
}
