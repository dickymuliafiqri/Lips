//! Aligner management: downloads a CTC forced-alignment model for karaoke
//! word timings and runs it on finished segments.
//!
//! Model layout (app_data_dir/aligners/<id>/):
//!   aligner.json   id, name, languages, repo, files
//!   voxalign.json  model config (voxalign)
//!   model.bpk       weights (voxalign)
//!
//! Default model: AxonPod MMS-300M (multilingual, Indonesian included).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};
use tokio::io::AsyncWriteExt;
use voxalign::{AlignOptions, Aligner, Device, Element};

use crate::engine::align_words::{match_words, tokens, TimedWord, WordTiming};

type CmdResult<T> = Result<T, String>;

pub const ALIGNER_ID: &str = "mms-300m";
pub const ALIGNER_REPO: &str = "AxonPod/voxalign-mms-300m";
pub const ALIGNER_CONFIG_FILE: &str = "voxalign.json";
pub const ALIGNER_WEIGHTS_FILE: &str = "model.bpk";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignerManifest {
    pub id: String,
    pub name: String,
    pub languages: Vec<String>,
    pub repo: String,
    pub sample_rate: u32,
    pub approx_size: u64,
}

pub struct AlignerState {
    pub loaded: Mutex<Option<(String, Arc<Aligner>)>>,
    pub cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl Default for AlignerState {
    fn default() -> Self {
        Self {
            loaded: Mutex::new(None),
            cancel: Mutex::new(None),
        }
    }
}

fn aligners_root(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("aligners")
}

pub fn aligner_dir(app_data_dir: &Path, id: &str) -> PathBuf {
    aligners_root(app_data_dir).join(id)
}

fn app_data(app: &tauri::AppHandle) -> CmdResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("app data dir: {e}"))
}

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

/// True when the aligner model files are present on disk.
pub fn is_installed(app_data_dir: &Path, id: &str) -> bool {
    let dir = aligner_dir(app_data_dir, id);
    dir.join(ALIGNER_CONFIG_FILE).exists() && dir.join(ALIGNER_WEIGHTS_FILE).exists()
}

fn read_manifest(dir: &Path) -> CmdResult<AlignerManifest> {
    let path = dir.join("aligner.json");
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
}

fn default_manifest() -> AlignerManifest {
    AlignerManifest {
        id: ALIGNER_ID.to_string(),
        name: "MMS-300M word aligner".to_string(),
        languages: vec!["id".into(), "en".into()],
        repo: ALIGNER_REPO.to_string(),
        sample_rate: 16000,
        approx_size: 0,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlignerStatus {
    pub id: String,
    pub installed: bool,
    pub languages: Vec<String>,
    pub name: String,
    pub repo: String,
}

#[tauri::command]
pub async fn get_aligner_status(app: tauri::AppHandle) -> CmdResult<AlignerStatus> {
    let data_dir = app_data(&app)?;
    let manifest = if is_installed(&data_dir, ALIGNER_ID) {
        read_manifest(&aligner_dir(&data_dir, ALIGNER_ID)).unwrap_or_else(|_| default_manifest())
    } else {
        default_manifest()
    };
    Ok(AlignerStatus {
        id: manifest.id.clone(),
        installed: is_installed(&data_dir, &manifest.id),
        languages: manifest.languages.clone(),
        name: manifest.name.clone(),
        repo: manifest.repo.clone(),
    })
}

async fn download_to(
    app: &tauri::AppHandle,
    url: &str,
    dest: &Path,
    cancel: &AtomicBool,
    base: u64,
    total: u64,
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
    let content_len = response.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("create {}: {e}", dest.display()))?;
    let mut stream = response.bytes_stream();
    let mut written = 0u64;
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
            "aligner-download-progress",
            serde_json::json!({
                "alignerId": ALIGNER_ID,
                "file": dest.file_name().and_then(|n| n.to_str()).unwrap_or("model"),
                "downloaded": base + written,
                "total": total.max(base + content_len)
            }),
        );
    }
    file.flush().await.map_err(|e| format!("flush: {e}"))?;
    Ok(written)
}

/// Downloads the aligner model (config + weights) from Hugging Face.
#[tauri::command]
pub async fn download_aligner(
    app: tauri::AppHandle,
    state: State<'_, AlignerState>,
) -> CmdResult<AlignerStatus> {
    let data_dir = app_data(&app)?;
    if is_installed(&data_dir, ALIGNER_ID) {
        return get_aligner_status(app).await;
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut guard = state.cancel.lock().map_err(|e| e.to_string())?;
        *guard = Some(cancel.clone());
    }

    let temp_dir = data_dir.join("downloads").join(format!("aligner-{ALIGNER_ID}"));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir).map_err(|e| format!("create temp dir: {e}"))?;

    let total = 0u64;
    let result = async {
        let config_url = format!("https://huggingface.co/{}/resolve/main/{}", ALIGNER_REPO, ALIGNER_CONFIG_FILE);
        let weights_url = format!("https://huggingface.co/{}/resolve/main/{}", ALIGNER_REPO, ALIGNER_WEIGHTS_FILE);
        let cfg = download_to(&app, &config_url, &temp_dir.join(ALIGNER_CONFIG_FILE), &cancel, 0, total).await?;
        download_to(&app, &weights_url, &temp_dir.join(ALIGNER_WEIGHTS_FILE), &cancel, cfg, total).await?;
        Ok::<(), String>(())
    }
    .await;

    {
        let mut guard = state.cancel.lock().map_err(|e| e.to_string())?;
        *guard = None;
    }

    if let Err(err) = result {
        let _ = std::fs::remove_dir_all(&temp_dir);
        let _ = app.emit("aligner-download-failed", serde_json::json!({ "error": err }));
        return Err(err);
    }

    let final_dir = aligner_dir(&data_dir, ALIGNER_ID);
    std::fs::create_dir_all(&final_dir).map_err(|e| format!("create aligner dir: {e}"))?;
    for name in [ALIGNER_CONFIG_FILE, ALIGNER_WEIGHTS_FILE] {
        let src = temp_dir.join(name);
        let dest = final_dir.join(name);
        let _ = std::fs::remove_file(&dest);
        std::fs::rename(&src, &dest)
            .or_else(|_| std::fs::copy(&src, &dest).map(|_| ()))
            .map_err(|e| format!("move {}: {e}", dest.display()))?;
    }
    let _ = std::fs::remove_dir_all(&temp_dir);

    let manifest = default_manifest();
    std::fs::write(
        final_dir.join("aligner.json"),
        serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("write manifest: {e}"))?;

    // Validate the model loads before reporting success.
    let _ = load_aligner(&state, &final_dir, ALIGNER_ID)?;
    get_aligner_status(app).await
}

#[tauri::command]
pub async fn cancel_aligner_download(state: State<'_, AlignerState>) -> CmdResult<()> {
    if let Some(flag) = state.cancel.lock().map_err(|e| e.to_string())?.as_ref() {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// Loads the aligner into memory (or returns the cached instance).
fn load_aligner(state: &AlignerState, dir: &Path, id: &str) -> CmdResult<Arc<Aligner>> {
    let mut guard = state.loaded.lock().map_err(|e| e.to_string())?;
    if let Some((loaded_id, aligner)) = guard.as_ref() {
        if loaded_id == id {
            return Ok(aligner.clone());
        }
    }
    let aligner = Aligner::load(dir, &Device::default())
        .map_err(|e| format!("load aligner {}: {e}", dir.display()))?;
    let aligner = Arc::new(aligner);
    *guard = Some((id.to_string(), aligner.clone()));
    Ok(aligner)
}

/// Reads a 16-bit PCM mono WAV as float samples + sample rate.
fn read_wav(path: &Path) -> CmdResult<(Vec<f32>, u32)> {
    let mut reader = hound::WavReader::open(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .map(|s| s.map(|v| v as f32 / i16::MAX as f32))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("decode {}: {e}", path.display()))?;
    Ok((samples, spec.sample_rate))
}

/// Converts voxalign's elements into timed words (seconds → seconds).
pub fn voxalign_words(output: &voxalign::AlignOutput) -> Vec<TimedWord> {
    let mut out = Vec::new();
    for element in output.elements.iter() {
        if let Element::Aligned { start, end, .. } = element {
            let text = output.text(element).trim().to_string();
            if !text.is_empty() {
                out.push(TimedWord {
                    start: *start,
                    end: *end,
                    text,
                });
            }
        }
    }
    out
}

/// Runs the aligner on one segment and stores `words_json` in the DB.
pub fn align_segment_with(
    data_dir: &Path,
    conn: &Connection,
    aligner: &Aligner,
    segment_id: &str,
    language: Option<&str>,
) -> CmdResult<Vec<WordTiming>> {
    let (text, audio_path, duration_ms): (String, Option<String>, Option<i64>) = conn
        .query_row(
            "SELECT text, audio_path, duration_ms FROM segments WHERE id = ?1",
            [segment_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| format!("segment {segment_id}: {e}"))?;
    let rel = audio_path.ok_or_else(|| "segment has no audio yet".to_string())?;
    let wav_path = data_dir.join(&rel);
    if !wav_path.exists() {
        return Err(format!("audio file missing: {}", wav_path.display()));
    }
    let (samples, sample_rate) = read_wav(&wav_path)?;
    let options = match language {
        Some(lang) => AlignOptions::for_language(lang),
        None => AlignOptions::default(),
    };
    let output = aligner
        .align(&samples, sample_rate, &text, &options)
        .map_err(|e| format!("align: {e}"))?;
    let timed = voxalign_words(&output);
    let original = tokens(&text);
    let fallback_end = duration_ms
        .map(|d| d.max(0) as u64)
        .unwrap_or((samples.len() as u64 * 1000) / sample_rate.max(1) as u64);
    let words = match_words(&original, &timed, fallback_end);
    let json = serde_json::to_string(&words).map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE segments SET words_json = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![json, chrono::Utc::now().timestamp_millis(), segment_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(words)
}

fn language_for_text(text: &str) -> &'static str {
    crate::engine::supertonic::detect_lang(text)
}

/// Aligns one segment (must have audio).
#[tauri::command]
pub async fn align_segment(
    app: tauri::AppHandle,
    state: State<'_, AlignerState>,
    segment_id: String,
) -> CmdResult<Vec<WordTiming>> {
    let data_dir = app_data(&app)?;
    if !is_installed(&data_dir, ALIGNER_ID) {
        return Err("aligner model is not installed".into());
    }
    let dir = aligner_dir(&data_dir, ALIGNER_ID);
    let aligner = load_aligner(&state, &dir, ALIGNER_ID)?;
    let conn = open_worker_db(&app)?;
    let text: String = conn
        .query_row("SELECT text FROM segments WHERE id = ?1", [&segment_id], |r| r.get(0))
        .map_err(|e| format!("segment {segment_id}: {e}"))?;
    let lang = language_for_text(&text).to_string();
    let words = align_segment_with(&data_dir, &conn, &aligner, &segment_id, Some(&lang))?;
    let _ = app.emit(
        "segment-aligned",
        serde_json::json!({ "segmentId": segment_id, "wordCount": words.len() }),
    );
    Ok(words)
}

/// Aligns every done segment of a chapter that has audio and no timings yet
/// (or all of them when `force` is true). Emits `align-progress` per segment.
#[tauri::command]
pub async fn align_chapter(
    app: tauri::AppHandle,
    state: State<'_, AlignerState>,
    chapter_id: String,
    force: Option<bool>,
) -> CmdResult<i64> {
    let data_dir = app_data(&app)?;
    if !is_installed(&data_dir, ALIGNER_ID) {
        return Err("aligner model is not installed".into());
    }
    let dir = aligner_dir(&data_dir, ALIGNER_ID);
    let aligner = load_aligner(&state, &dir, ALIGNER_ID)?;
    let conn = open_worker_db(&app)?;
    let force = force.unwrap_or(false);
    let rows: Vec<(String, String)> = {
        let sql = if force {
            "SELECT id, text FROM segments WHERE chapter_id = ?1 AND status = 'done' AND audio_path IS NOT NULL ORDER BY idx ASC"
        } else {
            "SELECT id, text FROM segments WHERE chapter_id = ?1 AND status = 'done' AND audio_path IS NOT NULL AND (words_json IS NULL OR words_json = '') ORDER BY idx ASC"
        };
        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map([&chapter_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        mapped.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    let total = rows.len() as i64;
    let mut count = 0i64;
    for (i, (segment_id, text)) in rows.iter().enumerate() {
        let lang = language_for_text(text).to_string();
        match align_segment_with(&data_dir, &conn, &aligner, segment_id, Some(&lang)) {
            Ok(_) => {
                count += 1;
                let _ = app.emit(
                    "align-progress",
                    serde_json::json!({
                        "chapterId": chapter_id, "segmentId": segment_id,
                        "done": i + 1, "total": total, "status": "done"
                    }),
                );
            }
            Err(err) => {
                let _ = app.emit(
                    "align-progress",
                    serde_json::json!({
                        "chapterId": chapter_id, "segmentId": segment_id,
                        "done": i + 1, "total": total, "status": "error", "error": err
                    }),
                );
            }
        }
    }
    Ok(count)
}

/// Whether word timings should be generated automatically after synthesis
/// (setting `align_after_generate`, default true when the aligner is installed).
pub fn auto_align_enabled(conn: &Connection, app_data_dir: &Path) -> bool {
    if !is_installed(app_data_dir, ALIGNER_ID) {
        return false;
    }
    match conn.query_row(
        "SELECT value FROM settings WHERE key = 'align_after_generate'",
        [],
        |r| r.get::<_, String>(0),
    ) {
        Ok(v) => v != "false",
        Err(_) => true,
    }
}

/// Aligns a finished segment automatically if the aligner is installed and
/// auto-alignment is enabled. Never fails the synthesis: errors are ignored.
pub fn maybe_auto_align(
    state: &AlignerState,
    app_data_dir: &Path,
    conn: &Connection,
    segment_id: &str,
) -> Option<Vec<WordTiming>> {
    if !auto_align_enabled(conn, app_data_dir) {
        return None;
    }
    let dir = aligner_dir(app_data_dir, ALIGNER_ID);
    let aligner = load_aligner(state, &dir, ALIGNER_ID).ok()?;
    let text: String = conn
        .query_row("SELECT text FROM segments WHERE id = ?1", [segment_id], |r| r.get(0))
        .ok()?;
    let lang = language_for_text(&text).to_string();
    align_segment_with(app_data_dir, conn, &aligner, segment_id, Some(&lang)).ok()
}

/// Keeps the API used by tests: the current status of the aligner setting.
pub fn align_after_generate_setting(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT value FROM settings WHERE key = 'align_after_generate'",
        [],
        |r| r.get::<_, String>(0),
    )
    .map(|v: String| v != "false")
    .unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_manifest_is_id_and_en() {
        let m = default_manifest();
        assert_eq!(m.id, "mms-300m");
        assert!(m.languages.contains(&"id".to_string()));
        assert!(m.languages.contains(&"en".to_string()));
    }

    #[test]
    fn aligner_not_installed_in_empty_dir() {
        let dir = std::env::temp_dir().join("lips-aligner-empty-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_installed(&dir, ALIGNER_ID));
    }

    #[test]
    fn auto_align_defaults_on_when_installed() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        assert!(align_after_generate_setting(&conn));
        conn.execute("INSERT INTO settings VALUES ('align_after_generate', 'false')", [])
            .unwrap();
        assert!(!align_after_generate_setting(&conn));
    }
}
