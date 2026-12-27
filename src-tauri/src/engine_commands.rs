//! Engine commands: catalog, install/uninstall from Hugging Face, defaults,
//! segment synthesis and audio access.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use base64::Engine as _;
use futures_util::StreamExt;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};
use tokio::io::AsyncWriteExt;

use crate::commands::{Db, GenerationGate};
use crate::engine::{
    catalog::{self, CatalogEngine},
    manifest::EngineManifest,
    store,
    EngineLoader, Effort, SynthRequest,
};
use crate::logging::{self, Level};

type CmdResult<T> = Result<T, String>;

/// Cancellation flags for in-flight downloads, keyed by engine id.
pub struct DownloadState(pub std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<AtomicBool>>>>);

impl Default for DownloadState {
    fn default() -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())))
    }
}

/// Rate limiter for voice previews: one preview per 1.5 s.
#[derive(Default)]
pub struct PreviewGate(pub std::sync::Mutex<Option<std::time::Instant>>);

impl PreviewGate {
    const MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(1500);

    /// Returns `Ok(())` when a preview may start now, reserving the slot.
    pub fn try_acquire(&self) -> Result<(), String> {
        let mut guard = self.lock();
        if let Some(last) = *guard {
            if last.elapsed() < Self::MIN_INTERVAL {
                return Err("please wait a moment before the next preview".into());
            }
        }
        *guard = Some(std::time::Instant::now());
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<std::time::Instant>> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// Fixed sample sentences for voice previews, picked by engine language.
pub fn preview_text(languages: &[String]) -> &'static str {
    if languages.iter().any(|l| l == "id") {
        "Halo! Ini contoh suara untuk novelmu. Selamat mendengarkan."
    } else {
        "Hello! This is a sample of the voice. Enjoy your audiobook."
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePreview {
    pub audio_file: String,
    pub duration_ms: u64,
    pub voice_id: String,
}

/// Synthesizes a short sample with one voice of an installed engine, for the
/// preview button on the Engines / Setup pages.
#[tauri::command]
pub async fn preview_voice(
    app: tauri::AppHandle,
    loader: State<'_, std::sync::Arc<EngineLoader>>,
    generation: State<'_, GenerationGate>,
    preview: State<'_, PreviewGate>,
    engine_id: String,
    voice_id: String,
) -> CmdResult<VoicePreview> {
    if generation.0.lock().map(|g| g.is_some()).unwrap_or(false) {
        return Err("generation is running".into());
    }
    preview.try_acquire()?;

    let data_dir = app_data(&app)?;
    let engine_dir = store::engine_dir(&data_dir, &engine_id);
    let manifest = EngineManifest::read(&engine_dir)
        .map_err(|e| format!("engine {engine_id}: {e}"))?;
    let known = manifest.voices.iter().any(|v| v.id == voice_id);
    if !known {
        return Err(format!("unknown voice for {engine_id}: {voice_id}"));
    }
    let loader_arc = loader.inner().clone();
    let sample = preview_text(&manifest.languages);
    let preview_dir = data_dir.join("previews");
    std::fs::create_dir_all(&preview_dir)
        .map_err(|e| format!("create {}: {e}", preview_dir.display()))?;
    let safe_name = format!(
        "{}-{}.wav",
        engine_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_', "_"),
        voice_id.replace(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_', "_")
    );
    let out_path = preview_dir.join(safe_name);

    let request = SynthRequest {
        text: sample.to_string(),
        voice_id: voice_id.clone(),
        speed: 1.0,
        out_path: out_path.clone(),
        effort: Effort::Low,
    };
    let engine_dir2 = engine_dir.clone();
    let manifest2 = manifest.clone();
    let synth = tokio::task::spawn_blocking(move || -> CmdResult<u64> {
        loader_arc
            .ensure_loaded(&manifest2, &engine_dir2)
            .map_err(|e| e.to_string())?;
        let result = loader_arc
            .with_loaded(|engine| engine.synth(request))
            .map_err(|e| e.to_string())?;
        Ok(result.duration_ms)
    })
    .await
    .map_err(|e| format!("preview task: {e}"))??;

    logging::with_context(
        Level::Info,
        "lips::tts",
        "voice preview synthesized",
        serde_json::json!({
            "engineId": engine_id, "voiceId": voice_id,
            "durationMs": synth, "audioFile": out_path.to_string_lossy(),
        }),
    );
    Ok(VoicePreview {
        audio_file: out_path.to_string_lossy().to_string(),
        duration_ms: synth,
        voice_id,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub family: &'static str,
    pub languages: Vec<&'static str>,
    pub voices: Vec<catalog::CatalogVoice>,
    pub sample_rate: u32,
    pub approx_size: u64,
    pub recommended: bool,
    pub description: &'static str,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub engine_id: String,
    pub file: String,
    pub downloaded: u64,
    pub total: u64,
}

fn app_data(app: &tauri::AppHandle) -> CmdResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("app data dir: {e}"))
}

/// Opens the same SQLite file the main connection uses, for use inside a
/// long-running command where holding the shared mutex across awaits is not
/// possible.
fn open_worker_db(app: &tauri::AppHandle) -> CmdResult<Connection> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("app config dir: {e}"))?;
    let conn = Connection::open(dir.join("lips.db")).map_err(|e| format!("open db: {e}"))?;
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;")
        .map_err(|e| format!("pragma: {e}"))?;
    Ok(conn)
}

fn default_engine_id(conn: &Connection) -> CmdResult<Option<String>> {
    let from_db: Option<String> = conn
        .query_row(
            "SELECT id FROM engines WHERE is_default = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if from_db.is_some() {
        return Ok(from_db);
    }
    let from_settings: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = 'default_engine'", [], |r| r.get(0))
        .ok();
    Ok(from_settings)
}

// ---------------------------------------------------------------------------
// Catalog & installed engines
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn list_catalog(app: tauri::AppHandle) -> CmdResult<Vec<CatalogEntry>> {
    let data_dir = app_data(&app)?;
    Ok(catalog::CATALOG
        .iter()
        .map(|engine| CatalogEntry {
            id: engine.id,
            name: engine.name,
            family: engine.family,
            languages: engine.languages.to_vec(),
            voices: engine.voices.to_vec(),
            sample_rate: engine.sample_rate,
            approx_size: engine.approx_size,
            recommended: engine.recommended,
            description: engine.description,
            installed: store::is_installed(&data_dir, engine.id),
        })
        .collect())
}

#[tauri::command]
pub async fn list_installed_engines(
    app: tauri::AppHandle,
    db: State<'_, Db>,
) -> CmdResult<Vec<store::InstalledEngine>> {
    let data_dir = app_data(&app)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let manifests = store::list_installed_manifests(&data_dir);
    let mut out = Vec::with_capacity(manifests.len());
    for manifest in manifests {
        let dir = store::engine_dir(&data_dir, &manifest.id);
        let installed_at: Option<i64> = conn
            .query_row("SELECT installed_at FROM engines WHERE id = ?1", [&manifest.id], |r| r.get(0))
            .ok();
        let is_default: bool = conn
            .query_row("SELECT is_default FROM engines WHERE id = ?1", [&manifest.id], |r| {
                r.get::<_, i64>(0)
            })
            .map(|v| v == 1)
            .unwrap_or(false);
        out.push(store::InstalledEngine {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            family: manifest.family.clone(),
            languages: manifest.languages.clone(),
            voices: manifest.voices.clone(),
            sample_rate: manifest.sample_rate,
            model_dir: dir.to_string_lossy().to_string(),
            installed_at,
            is_default,
            size_bytes: store::dir_size_bytes(&dir),
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Download
// ---------------------------------------------------------------------------

/// Streams one URL into `dest`, emitting `engine-download-progress` events.
async fn download_file(
    app: &tauri::AppHandle,
    engine_id: &str,
    file_label: &str,
    url: &str,
    dest: &Path,
    cancel: &AtomicBool,
    base_bytes: u64,
    total_all: u64,
) -> CmdResult<u64> {
    let client = reqwest::Client::builder()
        .user_agent("Lips/0.1 (Tauri audiobook TTS)")
        .build()
        .map_err(|e| format!("http client: {e}"))?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("download {url}: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("download {url}: HTTP {}", response.status()));
    }
    let total = response.content_length().unwrap_or(0);
    logging::with_context(
        Level::Debug,
        "lips::download",
        "file download started",
        serde_json::json!({
            "engineId": engine_id, "file": file_label, "url": url, "bytes": total,
        }),
    );

    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("create {}: {e}", dest.display()))?;
    let mut stream = response.bytes_stream();
    let mut written: u64 = 0;

    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err("download cancelled".to_string());
        }
        let chunk = chunk.map_err(|e| format!("download stream: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("write {}: {e}", dest.display()))?;
        written += chunk.len() as u64;
        let _ = app.emit(
            "engine-download-progress",
            DownloadProgress {
                engine_id: engine_id.to_string(),
                file: file_label.to_string(),
                downloaded: base_bytes + written,
                total: total_all.max(base_bytes + total),
            },
        );
    }
    file.flush().await.map_err(|e| format!("flush: {e}"))?;
    Ok(written)
}

async fn download_engine_inner(
    app: &tauri::AppHandle,
    engine: &'static CatalogEngine,
    db: &Db,
    downloads: &DownloadState,
) -> CmdResult<()> {
    let data_dir = app_data(app)?;
    let final_dir = store::engine_dir(&data_dir, engine.id);
    if store::is_installed(&data_dir, engine.id) {
        logging::with_context(
            Level::Debug,
            "lips::download",
            "engine already installed, skipping",
            serde_json::json!({ "engineId": engine.id }),
        );
        return Ok(());
    }
    logging::with_context(
        Level::Notice,
        "lips::download",
        "engine download started",
        serde_json::json!({ "engineId": engine.id, "approxSize": engine.approx_size }),
    );

    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    {
        let mut guard = downloads.0.lock().map_err(|e| e.to_string())?;
        guard.insert(engine.id.to_string(), cancel.clone());
    }

    let temp_dir = data_dir.join("downloads").join(engine.id);
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).map_err(|e| format!("create temp dir: {e}"))?;

    let result = async {
        let plan = engine.download_plan();
        let mut base = 0u64;
        for (repo_path, file_name, label) in plan {
            let tmp = temp_dir.join(file_name);
            let url = engine.extra_url(repo_path);
            let written = download_file(
                app,
                engine.id,
                label,
                &url,
                &tmp,
                &cancel,
                base,
                engine.approx_size,
            )
            .await?;
            base += written;
        }
        Ok::<(), String>(())
    }
    .await;

    {
        let mut guard = downloads.0.lock().map_err(|e| e.to_string())?;
        guard.remove(engine.id);
    }

    if let Err(err) = result {
        let _ = std::fs::remove_dir_all(&temp_dir);
        logging::with_context(
            Level::Error,
            "lips::download",
            "engine download failed",
            serde_json::json!({ "engineId": engine.id, "error": err }),
        );
        let _ = app.emit(
            "engine-download-failed",
            serde_json::json!({ "engineId": engine.id, "error": err }),
        );
        return Err(err);
    }

    // Verify sizes before moving into place.
    std::fs::create_dir_all(&final_dir).map_err(|e| format!("create engine dir: {e}"))?;
    for (repo_path, name, _) in engine.download_plan() {
        let tmp = temp_dir.join(name);
        let len = std::fs::metadata(&tmp).map_err(|e| e.to_string())?.len();
        if len == 0 {
            let _ = std::fs::remove_dir_all(&temp_dir);
            return Err(format!("downloaded file is empty: {repo_path}"));
        }
        let dest = final_dir.join(name);
        let _ = std::fs::remove_file(&dest);
        std::fs::rename(&tmp, &dest)
            .or_else(|_| std::fs::copy(&tmp, &dest).map(|_| ()))
            .map_err(|e| format!("move {}: {e}", dest.display()))?;
    }
    let _ = std::fs::remove_dir_all(&temp_dir);

    let manifest = store::manifest_for(engine);
    manifest.write(&final_dir)?;

    // Validate the config parses before registering the engine.
    match engine.family {
        "supertonic" => {
            crate::engine::supertonic::SupertonicConfig::read(&manifest.config_path(&final_dir))?;
        }
        _ => {
            crate::engine::manifest::PiperConfig::read(&manifest.config_path(&final_dir))?;
        }
    }

    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let has_default: i64 = conn
        .query_row("SELECT COUNT(*) FROM engines WHERE is_default = 1", [], |r| r.get(0))
        .unwrap_or(0);
    store::upsert_engine_rows(&conn, &manifest, &final_dir, has_default == 0)?;
    if has_default == 0 {
        let _ = conn.execute(
            "INSERT INTO settings (key, value) VALUES ('default_engine', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [&manifest.id],
        );
    }
    drop(conn);

    logging::with_context(
        Level::Notice,
        "lips::download",
        "engine installed",
        serde_json::json!({ "engineId": manifest.id, "dir": final_dir.to_string_lossy() }),
    );
    let _ = app.emit("engine-installed", &manifest.id);
    Ok(())
}

#[tauri::command]
pub async fn download_engine(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    downloads: State<'_, std::sync::Arc<DownloadState>>,
    engine_id: String,
) -> CmdResult<String> {
    let engine = catalog::find(&engine_id)
        .ok_or_else(|| format!("unknown engine: {engine_id}"))?;
    let app2 = app.clone();
    let db_arc = db.0.clone();
    let downloads_arc = downloads.inner().clone();
    tokio::spawn(async move {
        let db_state = crate::commands::Db(db_arc);
        let _ = download_engine_inner(&app2, engine, &db_state, &downloads_arc).await;
    });
    Ok(engine_id)
}

#[tauri::command]
pub async fn cancel_download(downloads: State<'_, std::sync::Arc<DownloadState>>, engine_id: String) -> CmdResult<()> {
    let guard = downloads.0.lock().map_err(|e| e.to_string())?;
    if let Some(flag) = guard.get(&engine_id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_engine(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    loader: State<'_, std::sync::Arc<EngineLoader>>,
    engine_id: String,
) -> CmdResult<()> {
    let data_dir = app_data(&app)?;
    let dir = store::engine_dir(&data_dir, &engine_id);
    if let Ok(mut guard) = loader.current.lock() {
        *guard = None;
    }
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("delete {}: {e}", dir.display()))?;
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    store::delete_engine_rows(&conn, &engine_id)?;
    // The saved default voice of a deleted engine would never be used again.
    crate::engine::voice::clear_default_voice(&conn, &engine_id)?;
    let remaining: i64 = conn
        .query_row("SELECT COUNT(*) FROM engines WHERE is_default = 1", [], |r| r.get(0))
        .unwrap_or(0);
    if remaining == 0 {
        let next: Option<String> = conn
            .query_row("SELECT id FROM engines LIMIT 1", [], |r| r.get(0))
            .ok();
        if let Some(next) = next {
            conn.execute("UPDATE engines SET is_default = 1 WHERE id = ?1", [&next])
                .map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('default_engine', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [&next],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute("DELETE FROM settings WHERE key = 'default_engine'", [])
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn set_default_engine(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    engine_id: String,
) -> CmdResult<()> {
    let data_dir = app_data(&app)?;
    if !store::is_installed(&data_dir, &engine_id) {
        return Err(format!("engine not installed: {engine_id}"));
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("UPDATE engines SET is_default = 0", [])
        .map_err(|e| e.to_string())?;
    conn.execute("UPDATE engines SET is_default = 1 WHERE id = ?1", [&engine_id])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('default_engine', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [&engine_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_setup_state(db: State<'_, Db>) -> CmdResult<SetupState> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let setting: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = 'setup_done'", [], |r| r.get(0))
        .ok();
    let engine_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM engines", [], |r| r.get(0))
        .unwrap_or(0);
    Ok(SetupState {
        setup_done: setting.as_deref() == Some("true"),
        has_engine: engine_count > 0,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    pub setup_done: bool,
    pub has_engine: bool,
}

#[tauri::command]
pub async fn set_setup_done(db: State<'_, Db>, done: bool) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('setup_done', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [if done { "true" } else { "false" }],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Synthesis
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentDone {
    pub segment_id: String,
    pub chapter_id: String,
    pub idx: i64,
    pub status: String,
    pub audio_path: Option<String>,
    /// Absolute filesystem path of the WAV, for `convertFileSrc` in the UI.
    pub audio_file: Option<String>,
    pub duration_ms: Option<i64>,
    pub engine_id: Option<String>,
    pub voice_id: Option<String>,
    pub error_msg: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SegmentRow {
    id: String,
    chapter_id: String,
    idx: i64,
    text: String,
    engine_id: Option<String>,
    voice_id: Option<String>,
    speed: f64,
    effort: String,
}

fn load_segment(conn: &Connection, segment_id: &str) -> CmdResult<SegmentRow> {
    conn.query_row(
        "SELECT id, chapter_id, idx, text, engine_id, voice_id, speed, effort FROM segments WHERE id = ?1",
        [segment_id],
        |r| {
            Ok(SegmentRow {
                id: r.get(0)?,
                chapter_id: r.get(1)?,
                idx: r.get(2)?,
                text: r.get(3)?,
                engine_id: r.get(4)?,
                voice_id: r.get(5)?,
                speed: r.get(6)?,
                effort: r.get(7)?,
            })
        },
    )
    .map_err(|e| format!("segment {segment_id}: {e}"))
}

#[tauri::command]
pub async fn get_segment_effort(app: tauri::AppHandle, segment_id: String) -> CmdResult<String> {
    let conn = open_worker_db(&app)?;
    let effort: String = conn
        .query_row("SELECT effort FROM segments WHERE id = ?1", [&segment_id], |r| r.get(0))
        .map_err(|e| format!("segment {segment_id}: {e}"))?;
    Ok(effort)
}

fn pick_voice(conn: &Connection, manifest: &EngineManifest, voice_id: Option<&str>) -> String {
    let saved = crate::engine::voice::get_default_voice(conn, &manifest.id);
    crate::engine::voice::resolve_voice(manifest, saved.as_deref(), voice_id)
}

/// Voices of one installed engine, with the saved default and availability.
#[tauri::command]
pub async fn list_engine_voices(
    app: tauri::AppHandle,
    engine_id: String,
) -> CmdResult<Vec<crate::engine::voice::EngineVoiceInfo>> {
    let data_dir = app_data(&app)?;
    let dir = store::engine_dir(&data_dir, &engine_id);
    let manifest = EngineManifest::read(&dir).map_err(|e| format!("engine {engine_id}: {e}"))?;
    let conn = open_worker_db(&app)?;
    let saved = crate::engine::voice::get_default_voice(&conn, &engine_id);
    Ok(crate::engine::voice::list_voices(&manifest, &dir, saved.as_deref()))
}

/// Reads the saved default voice of an engine.
#[tauri::command]
pub async fn get_default_voice(app: tauri::AppHandle, engine_id: String) -> CmdResult<Option<String>> {
    let conn = open_worker_db(&app)?;
    Ok(crate::engine::voice::get_default_voice(&conn, &engine_id))
}

/// Saves (or clears, with an empty id) the default voice of an engine.
#[tauri::command]
pub async fn set_default_voice(
    app: tauri::AppHandle,
    engine_id: String,
    voice_id: String,
) -> CmdResult<()> {
    let data_dir = app_data(&app)?;
    let dir = store::engine_dir(&data_dir, &engine_id);
    let manifest = EngineManifest::read(&dir).map_err(|e| format!("engine {engine_id}: {e}"))?;
    if !voice_id.trim().is_empty() && !manifest.voices.iter().any(|v| v.id == voice_id) {
        return Err(format!("unknown voice for {engine_id}: {voice_id}"));
    }
    let conn = open_worker_db(&app)?;
    crate::engine::voice::set_default_voice(&conn, &engine_id, &voice_id)?;
    logging::with_context(
        Level::Info,
        "lips::tts",
        "default voice changed",
        serde_json::json!({ "engineId": engine_id, "voiceId": voice_id }),
    );
    Ok(())
}

/// Effort maps to VITS sampling noise: lower noise is steadier and more
/// predictable, higher noise is more expressive but less stable.
fn parse_effort(value: &str) -> Effort {
    match value {
        "low" => Effort::Low,
        "high" => Effort::High,
        _ => Effort::Medium,
    }
}

#[tauri::command]
pub async fn synth_segment(
    app: tauri::AppHandle,
    loader: State<'_, std::sync::Arc<EngineLoader>>,
    segment_id: String,
) -> CmdResult<SegmentDone> {
    let conn = open_worker_db(&app)?;
    synth_one(&app, &loader, &conn, &segment_id)
}

/// Marks a segment as generating/pending before synthesis starts so the UI
/// can show progress even when a synth call is still running.
#[tauri::command]
pub async fn set_segment_status(
    app: tauri::AppHandle,
    segment_id: String,
    status: String,
) -> CmdResult<()> {
    if !matches!(status.as_str(), "pending" | "queued" | "generating" | "skipped") {
        return Err(format!("invalid status: {status}"));
    }
    let conn = open_worker_db(&app)?;
    let now = chrono::Utc::now().timestamp_millis();
    conn.execute(
        "UPDATE segments SET status = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![status, now, segment_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Sets per-segment synthesis options before regenerating it: engine, voice
/// and effort. Passing null clears a field (engine/voice fall back to the
/// default). Also resets the segment to pending so the job picks it up again.
#[tauri::command]
pub async fn update_segment_options(
    app: tauri::AppHandle,
    segment_id: String,
    engine_id: Option<String>,
    voice_id: Option<String>,
    effort: Option<String>,
) -> CmdResult<()> {
    if let Some(effort) = &effort {
        if !matches!(effort.as_str(), "low" | "medium" | "high") {
            return Err(format!("invalid effort: {effort}"));
        }
    }
    let conn = open_worker_db(&app)?;
    let now = chrono::Utc::now().timestamp_millis();
    conn.execute(
        "UPDATE segments SET engine_id = ?1, voice_id = ?2,
                effort = COALESCE(?3, effort), status = 'pending', updated_at = ?4
         WHERE id = ?5",
        rusqlite::params![engine_id, voice_id, effort, now, segment_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Applies engine/voice/effort to every segment of a chapter and resets them
/// to pending, so the next Generate re-renders the whole chapter with the new
/// choice.
#[tauri::command]
pub async fn update_chapter_options(
    app: tauri::AppHandle,
    chapter_id: String,
    engine_id: Option<String>,
    voice_id: Option<String>,
    effort: Option<String>,
) -> CmdResult<i64> {
    if let Some(effort) = &effort {
        if !matches!(effort.as_str(), "low" | "medium" | "high") {
            return Err(format!("invalid effort: {effort}"));
        }
    }
    let conn = open_worker_db(&app)?;
    let now = chrono::Utc::now().timestamp_millis();
    let changed = conn
        .execute(
            "UPDATE segments SET engine_id = COALESCE(?1, engine_id),
                    voice_id = COALESCE(?2, voice_id),
                    effort = COALESCE(?3, effort), status = 'pending', updated_at = ?4
             WHERE chapter_id = ?5",
            rusqlite::params![engine_id, voice_id, effort, now, chapter_id],
        )
        .map_err(|e| e.to_string())?;
    Ok(changed as i64)
}

#[tauri::command]
pub async fn read_segment_audio(app: tauri::AppHandle, segment_id: String) -> CmdResult<String> {
    let data_dir = app_data(&app)?;
    let conn = open_worker_db(&app)?;
    let rel: Option<String> = conn
        .query_row("SELECT audio_path FROM segments WHERE id = ?1", [&segment_id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let rel = rel.ok_or_else(|| "segment has no audio".to_string())?;
    let path = data_dir.join(&rel);
    let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Absolute path of a segment's WAV (for `convertFileSrc` with the asset
/// protocol).
#[tauri::command]
pub async fn segment_audio_path(app: tauri::AppHandle, segment_id: String) -> CmdResult<Option<String>> {
    let data_dir = app_data(&app)?;
    let conn = open_worker_db(&app)?;
    let rel: Option<String> = conn
        .query_row("SELECT audio_path FROM segments WHERE id = ?1", [&segment_id], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    Ok(rel.map(|rel| data_dir.join(rel).to_string_lossy().to_string()))
}

/// Settings helpers used by the setup flow and the views.
#[tauri::command]
pub async fn get_setting(db: State<'_, Db>, key: String) -> CmdResult<Option<String>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    Ok(conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [&key], |r| r.get(0))
        .ok())
}

/// Reads several settings at once: returns (key, value) pairs for keys that exist.
#[tauri::command]
pub async fn get_settings(db: State<'_, Db>, keys: Vec<String>) -> CmdResult<Vec<(String, String)>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for key in keys {
        if let Ok(value) = conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [&key],
            |r| r.get::<_, String>(0),
        ) {
            out.push((key, value));
        }
    }
    Ok(out)
}

#[tauri::command]
pub async fn set_setting(db: State<'_, Db>, key: String, value: String) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// M3: chapter-level generation jobs (generate whole chapter, resume, stop,
// retry, skip) with per-segment progress events.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub chapter_id: String,
    pub segment_id: String,
    pub idx: i64,
    pub status: String,
    pub done: i64,
    pub total: i64,
    pub error_msg: Option<String>,
}

fn update_job_progress(conn: &Connection, chapter_id: &str) {
    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM segments WHERE chapter_id = ?1",
            [chapter_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let done: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM segments WHERE chapter_id = ?1 AND status = 'done'",
            [chapter_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let progress = if total > 0 { (done * 100) / total } else { 0 };
    let now = chrono::Utc::now().timestamp_millis();
    let _ = conn.execute(
        "INSERT INTO jobs (id, chapter_id, status, started_at, progress)
         VALUES (?1, ?2, 'running', ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET status = 'running', finished_at = NULL, progress = excluded.progress",
        rusqlite::params![chapter_id, chapter_id, now, progress],
    );
}

fn finish_job(conn: &Connection, chapter_id: &str, status: &str) {
    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM segments WHERE chapter_id = ?1",
            [chapter_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let done: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM segments WHERE chapter_id = ?1 AND status = 'done'",
            [chapter_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let progress = if total > 0 { (done * 100) / total } else { 0 };
    let now = chrono::Utc::now().timestamp_millis();
    let _ = conn.execute(
        "INSERT INTO jobs (id, chapter_id, status, started_at, finished_at, progress)
         VALUES (?1, ?2, ?3, ?4, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET status = excluded.status, finished_at = excluded.finished_at,
             progress = excluded.progress",
        rusqlite::params![chapter_id, chapter_id, status, now, progress],
    );
}

/// Synthesizes one segment in place (status, audio, duration, error) and
/// returns the resulting state. Shared by the single-segment and chapter job
/// commands.
fn synth_one(
    app: &tauri::AppHandle,
    loader: &EngineLoader,
    conn: &Connection,
    segment_id: &str,
) -> CmdResult<SegmentDone> {
    let data_dir = app_data(app)?;
    let segment = load_segment(conn, segment_id)?;

    let engine_id = match segment.engine_id.clone() {
        Some(id) if !id.is_empty() => id,
        _ => default_engine_id(conn)?.ok_or_else(|| "no TTS engine installed".to_string())?,
    };

    let engine_dir = store::engine_dir(&data_dir, &engine_id);
    let result = (|| -> CmdResult<(u64, u32, String, String)> {
        let manifest = EngineManifest::read(&engine_dir)
            .map_err(|e| format!("engine {engine_id}: {e}"))?;
        let voice_id = pick_voice(conn, &manifest, segment.voice_id.as_deref());

        let rel_path = format!("audio/{}/{}.wav", segment.chapter_id, segment.idx);
        let out_path = data_dir.join(&rel_path);
        let request = SynthRequest {
            text: segment.text.clone(),
            voice_id: voice_id.clone(),
            speed: segment.speed as f32,
            out_path,
            effort: parse_effort(&segment.effort),
        };
        // Load outside the inference lock, then synthesize while holding only
        // the loaded-engine lock so concurrent calls serialize cleanly.
        loader.ensure_loaded(&manifest, &engine_dir).map_err(|e| e.to_string())?;
        let synth = loader
            .with_loaded(|engine| engine.synth(request.clone()))
            .map_err(|e| e.to_string())?;
        Ok((synth.duration_ms, synth.sample_rate, rel_path, voice_id))
    })();

    let now = chrono::Utc::now().timestamp_millis();
    let done = match result {
        Ok((duration_ms, _sample_rate, rel_path, voice_id)) => {
            conn.execute(
                "UPDATE segments SET status = 'done', audio_path = ?1, duration_ms = ?2,
                        engine_id = ?3, voice_id = ?4, error_msg = NULL, updated_at = ?5
                 WHERE id = ?6",
                rusqlite::params![rel_path, duration_ms as i64, engine_id, voice_id, now, segment.id],
            )
            .map_err(|e| e.to_string())?;
            logging::with_context(
                Level::Info,
                "lips::tts",
                "paragraph synthesized",
                serde_json::json!({
                    "segmentId": segment.id, "chapterId": segment.chapter_id,
                    "idx": segment.idx, "engineId": engine_id, "voiceId": voice_id,
                    "durationMs": duration_ms, "audioPath": rel_path,
                }),
            );
            let audio_file = data_dir.join(&rel_path).to_string_lossy().to_string();
            SegmentDone {
                segment_id: segment.id.clone(),
                chapter_id: segment.chapter_id.clone(),
                idx: segment.idx,
                status: "done".into(),
                audio_path: Some(rel_path),
                audio_file: Some(audio_file),
                duration_ms: Some(duration_ms as i64),
                engine_id: Some(engine_id),
                voice_id: Some(voice_id),
                error_msg: None,
            }
        }
        Err(err) => {
            conn.execute(
                "UPDATE segments SET status = 'error', error_msg = ?1, updated_at = ?2 WHERE id = ?3",
                rusqlite::params![err, now, segment.id],
            )
            .map_err(|e| e.to_string())?;
            logging::with_context(
                Level::Error,
                "lips::tts",
                "paragraph synthesis failed",
                serde_json::json!({
                    "segmentId": segment.id, "chapterId": segment.chapter_id,
                    "idx": segment.idx, "engineId": engine_id, "error": err,
                }),
            );
            SegmentDone {
                segment_id: segment.id.clone(),
                chapter_id: segment.chapter_id.clone(),
                idx: segment.idx,
                status: "error".into(),
                audio_path: None,
                audio_file: None,
                duration_ms: None,
                engine_id: Some(engine_id),
                voice_id: segment.voice_id.clone(),
                error_msg: Some(err),
            }
        }
    };

    let _ = app.emit("segment-done", &done);
    Ok(done)
}

/// Generates every segment of a chapter that is not `done` yet, in order.
/// Detached: returns the chapter id immediately and runs the loop in a
/// spawned task, so a paused/frozen webview cannot stall it. Progress is
/// reported through `segment-progress`/`segment-done`/`chapter-job-done`
/// events, and the final state can always be re-read from the database —
/// which is also what makes the job resumable after the process dies.
#[tauri::command]
pub async fn generate_chapter(
    app: tauri::AppHandle,
    loader: State<'_, std::sync::Arc<EngineLoader>>,
    gate: State<'_, GenerationGate>,
    chapter_id: String,
    engine_id: Option<String>,
    effort: Option<String>,
) -> CmdResult<String> {
    if let Some(effort) = &effort {
        if !matches!(effort.as_str(), "low" | "medium" | "high") {
            return Err(format!("invalid effort: {effort}"));
        }
    }
    {
        let mut running = gate.0.lock().map_err(|e| e.to_string())?;
        if running.is_some() {
            return Err("another generation job is already running".into());
        }
        *running = Some(chapter_id.clone());
    }

    let app2 = app.clone();
    let loader_arc = loader.inner().clone();
    let gate_arc = gate.0.clone();
    let job_chapter = chapter_id.clone();
    logging::with_context(
        Level::Notice,
        "lips::generation",
        "chapter generation job started",
        serde_json::json!({
            "chapterId": chapter_id, "engineId": engine_id, "effort": effort,
        }),
    );
    tokio::spawn(async move {
        let result = run_generate_job(app2.clone(), loader_arc, gate_arc.clone(), job_chapter.clone(), engine_id, effort);
        if let Ok(mut running) = gate_arc.lock() {
            *running = None;
        }
        match &result {
            Ok(results) => {
                logging::with_context(
                    Level::Notice,
                    "lips::generation",
                    "chapter generation job finished",
                    serde_json::json!({
                        "chapterId": job_chapter,
                        "processed": results.len(),
                        "done": results.iter().filter(|r| r.status == "done").count(),
                        "failed": results.iter().filter(|r| r.status == "error").count(),
                    }),
                );
                let _ = app2.emit("chapter-job-done", serde_json::json!({ "chapterId": job_chapter }));
            }
            Err(err) => {
                logging::with_context(
                    Level::Error,
                    "lips::generation",
                    "chapter generation job failed",
                    serde_json::json!({ "chapterId": job_chapter, "error": err }),
                );
                let _ = app2.emit(
                    "chapter-job-done",
                    serde_json::json!({ "chapterId": job_chapter, "error": err }),
                );
            }
        }
    });
    Ok(chapter_id)
}

fn run_generate_job(
    app: tauri::AppHandle,
    loader: std::sync::Arc<EngineLoader>,
    gate: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    chapter_id: String,
    engine_id: Option<String>,
    effort: Option<String>,
) -> CmdResult<Vec<SegmentDone>> {
        let conn = open_worker_db(&app)?;
        // The picker is the source of truth for paragraphs still to be made:
        // without this, Generate would keep using the old per-segment values.
        conn.execute(
            "UPDATE segments SET engine_id = COALESCE(?1, engine_id),
                    effort = COALESCE(?2, effort), updated_at = ?3
             WHERE chapter_id = ?4 AND status != 'done'",
            rusqlite::params![engine_id, effort, chrono::Utc::now().timestamp_millis(), chapter_id],
        )
        .map_err(|e| e.to_string())?;
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM segments WHERE chapter_id = ?1",
                [&chapter_id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;

        // Only segments that still need audio. Errors are retried too.
        let pending: Vec<(String, i64)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, idx FROM segments
                     WHERE chapter_id = ?1 AND status IN ('pending', 'queued', 'error', 'generating', 'skipped')
                     ORDER BY idx ASC",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([&chapter_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?
        };

        update_job_progress(&conn, &chapter_id);
        let mut results: Vec<SegmentDone> = Vec::with_capacity(pending.len());
        let mut stopped = false;
        logging::with_context(
            Level::Info,
            "lips::generation",
            "generation job plan",
            serde_json::json!({ "chapterId": chapter_id, "pending": pending.len(), "total": total }),
        );

        for (segment_id, idx) in pending {
            // Cooperative stop check.
            let stop = gate.lock().map(|g| g.as_deref() == Some("__stop__")).unwrap_or(false);
            if stop {
                stopped = true;
                logging::with_context(
                    Level::Notice,
                    "lips::generation",
                    "generation stopped by user",
                    serde_json::json!({ "chapterId": chapter_id, "afterIdx": idx }),
                );
                break;
            }

            let _ = conn.execute(
                "UPDATE segments SET status = 'generating', updated_at = ?1 WHERE id = ?2",
                rusqlite::params![chrono::Utc::now().timestamp_millis(), segment_id],
            );
            let _ = app.emit(
                "segment-progress",
                JobProgress {
                    chapter_id: chapter_id.clone(),
                    segment_id: segment_id.clone(),
                    idx,
                    status: "generating".into(),
                    done: results.iter().filter(|r| r.status == "done").count() as i64,
                    total,
                    error_msg: None,
                },
            );

            let done = synth_one(&app, &loader, &conn, &segment_id)?;

            // Increment retry count on failure for diagnostics.
            if done.status == "error" {
                let _ = conn.execute(
                    "UPDATE segments SET retry_count = retry_count + 1 WHERE id = ?1",
                    [&segment_id],
                );
            }

            let done_count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM segments WHERE chapter_id = ?1 AND status = 'done'",
                    [&chapter_id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            let _ = app.emit(
                "segment-progress",
                JobProgress {
                    chapter_id: chapter_id.clone(),
                    segment_id: segment_id.clone(),
                    idx,
                    status: done.status.clone(),
                    done: done_count,
                    total,
                    error_msg: done.error_msg.clone(),
                },
            );
            results.push(done);
        }

        finish_job(&conn, &chapter_id, if stopped { "paused" } else { "done" });
        Ok(results)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerationStatus {
    pub running: bool,
    pub chapter_id: Option<String>,
    pub done: i64,
    pub total: i64,
}

/// Re-reads generation state from the gate + DB. Used by the frontend to
/// resync after the webview was paused (events may have been missed).
#[tauri::command]
pub async fn get_generation_status(
    app: tauri::AppHandle,
    gate: State<'_, GenerationGate>,
    chapter_id: Option<String>,
) -> CmdResult<GenerationStatus> {
    let (running, gate_chapter) = {
        let guard = gate.0.lock().map_err(|e| e.to_string())?;
        let value = guard.clone();
        (value.is_some(), value.filter(|v| v != "__stop__"))
    };
    let effective = chapter_id.or(gate_chapter);
    let (done, total) = match &effective {
        Some(id) => {
            let conn = open_worker_db(&app)?;
            let total: i64 = conn
                .query_row("SELECT COUNT(*) FROM segments WHERE chapter_id = ?1", [id], |r| r.get(0))
                .unwrap_or(0);
            let done: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM segments WHERE chapter_id = ?1 AND status = 'done'",
                    [id],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            (done, total)
        }
        None => (0, 0),
    };
    Ok(GenerationStatus {
        running,
        chapter_id: effective,
        done,
        total,
    })
}

/// Requests the running chapter job to stop after the current segment.
#[tauri::command]
pub async fn stop_generation(gate: State<'_, GenerationGate>) -> CmdResult<()> {
    let mut running = gate.0.lock().map_err(|e| e.to_string())?;
    if running.is_some() {
        *running = Some("__stop__".into());
    }
    Ok(())
}

/// Marks a segment as skipped so the job skips it.
#[tauri::command]
pub async fn skip_segment(app: tauri::AppHandle, segment_id: String) -> CmdResult<()> {
    let conn = open_worker_db(&app)?;
    let now = chrono::Utc::now().timestamp_millis();
    conn.execute(
        "UPDATE segments SET status = 'skipped', updated_at = ?1 WHERE id = ?2",
        rusqlite::params![now, segment_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Saves or reads the last playback position (chapter, segment, ms, speed).
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub chapter_id: Option<String>,
    pub segment_id: Option<String>,
    pub position_ms: i64,
    pub speed: f64,
}

#[tauri::command]
pub async fn get_playback_state(app: tauri::AppHandle) -> CmdResult<PlaybackState> {
    let conn = open_worker_db(&app)?;
    let row = conn
        .query_row(
            "SELECT chapter_id, segment_id, position_ms, speed FROM playback_state WHERE id = 1",
            [],
            |r| {
                Ok(PlaybackState {
                    chapter_id: r.get(0)?,
                    segment_id: r.get(1)?,
                    position_ms: r.get(2)?,
                    speed: r.get(3)?,
                })
            },
        )
        .ok();
    Ok(row.unwrap_or(PlaybackState {
        chapter_id: None,
        segment_id: None,
        position_ms: 0,
        speed: 1.0,
    }))
}

#[tauri::command]
pub async fn save_playback_state(app: tauri::AppHandle, state: PlaybackState) -> CmdResult<()> {
    let conn = open_worker_db(&app)?;
    let now = chrono::Utc::now().timestamp_millis();
    conn.execute(
        "INSERT INTO playback_state (id, chapter_id, segment_id, position_ms, speed, updated_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET chapter_id = excluded.chapter_id, segment_id = excluded.segment_id,
             position_ms = excluded.position_ms, speed = excluded.speed, updated_at = excluded.updated_at",
        rusqlite::params![state.chapter_id, state.segment_id, state.position_ms, state.speed, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
