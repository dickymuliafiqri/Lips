//! Voice selection helpers: which voices an engine exposes, which voice is the
//! default for an engine, and which voice a synthesis call should use.
//!
//! Priority for a synthesis call:
//!   1. the paragraph's own `voice_id`
//!   2. the per-engine default voice saved by the user (`default_voice:<engineId>`)
//!   3. the first voice of the engine manifest

use rusqlite::Connection;
use serde::Serialize;
use std::path::Path;

use super::manifest::EngineManifest;

/// Key in the `settings` table holding the preferred voice for one engine.
pub fn default_voice_key(engine_id: &str) -> String {
    format!("default_voice:{engine_id}")
}

/// One voice of an installed engine, as the UI should show it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineVoiceInfo {
    pub id: String,
    pub name: String,
    pub language: String,
    pub gender: Option<String>,
    /// True when this voice is the engine's saved default.
    pub is_default: bool,
    /// False when the style/speaker data is missing on disk.
    pub is_available: bool,
}

/// Reads the saved default voice of an engine, if any.
pub fn get_default_voice(conn: &Connection, engine_id: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        [default_voice_key(engine_id)],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .map(|v| v.trim().to_string())
    .filter(|v| !v.is_empty())
}

/// Saves the default voice of an engine. Passing an empty string removes it.
pub fn set_default_voice(conn: &Connection, engine_id: &str, voice_id: &str) -> Result<(), String> {
    let key = default_voice_key(engine_id);
    if voice_id.trim().is_empty() {
        conn.execute("DELETE FROM settings WHERE key = ?1", [&key])
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, voice_id.trim()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Removes the saved default voice of an engine (called when it is deleted).
pub fn clear_default_voice(conn: &Connection, engine_id: &str) -> Result<(), String> {
    conn.execute(
        "DELETE FROM settings WHERE key = ?1",
        [default_voice_key(engine_id)],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// True when the voice data for `voice_id` exists on disk inside `dir`.
/// Supertonic stores `<voice>.json`, Piper/Arbo use `speaker_0` from the
/// model config (always available once the model files exist).
pub fn voice_file_available(dir: &Path, family: &str, voice_id: &str) -> bool {
    if family == "supertonic" {
        dir.join(format!("{voice_id}.json")).exists()
    } else {
        dir.join("model.onnx").exists()
            || std::fs::read_dir(dir)
                .map(|entries| entries.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".onnx")))
                .unwrap_or(false)
    }
}

/// Builds the voice list for one engine, flagging saved default and missing
/// style files.
pub fn list_voices(
    manifest: &EngineManifest,
    dir: &Path,
    saved_default: Option<&str>,
) -> Vec<EngineVoiceInfo> {
    let fallback_default = saved_default
        .filter(|id| manifest.voices.iter().any(|v| v.id == *id))
        .map(|s| s.to_string())
        .or_else(|| manifest.voices.first().map(|v| v.id.clone()));
    manifest
        .voices
        .iter()
        .map(|voice| EngineVoiceInfo {
            id: voice.id.clone(),
            name: voice.name.clone(),
            language: voice.language.clone(),
            gender: voice.gender.clone(),
            is_default: fallback_default.as_deref() == Some(voice.id.as_str()),
            is_available: voice_file_available(dir, &manifest.family, &voice.id),
        })
        .collect()
}

/// Resolves the voice a synthesis call should use, in priority order:
/// paragraph voice → saved engine default → first manifest voice.
pub fn resolve_voice(
    manifest: &EngineManifest,
    saved_default: Option<&str>,
    requested: Option<&str>,
) -> String {
    let is_known = |id: &str| manifest.voices.iter().any(|voice| voice.id == id);
    if let Some(requested) = requested {
        if is_known(requested) {
            return requested.to_string();
        }
    }
    if let Some(saved) = saved_default {
        if is_known(saved) {
            return saved.to_string();
        }
    }
    manifest
        .voices
        .first()
        .map(|v| v.id.clone())
        .unwrap_or_else(|| "speaker_0".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::catalog::CATALOG;
    use crate::engine::store::manifest_for;

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../../migrations/schema.sql")).unwrap();
        conn
    }

    fn supertonic_manifest() -> EngineManifest {
        let engine = CATALOG.iter().find(|e| e.id == "supertonic-3").unwrap();
        manifest_for(engine)
    }

    #[test]
    fn default_voice_round_trip() {
        let conn = conn();
        assert_eq!(get_default_voice(&conn, "supertonic-3"), None);
        set_default_voice(&conn, "supertonic-3", "F2").unwrap();
        assert_eq!(get_default_voice(&conn, "supertonic-3").as_deref(), Some("F2"));
        set_default_voice(&conn, "supertonic-3", "  ").unwrap();
        assert_eq!(get_default_voice(&conn, "supertonic-3"), None);
    }

    #[test]
    fn default_voice_keys_are_per_engine() {
        let conn = conn();
        set_default_voice(&conn, "supertonic-3", "M1").unwrap();
        set_default_voice(&conn, "piper-en_US-lessac-medium", "speaker_0").unwrap();
        assert_eq!(get_default_voice(&conn, "supertonic-3").as_deref(), Some("M1"));
        clear_default_voice(&conn, "supertonic-3").unwrap();
        assert_eq!(get_default_voice(&conn, "supertonic-3"), None);
        assert_eq!(get_default_voice(&conn, "piper-en_US-lessac-medium").as_deref(), Some("speaker_0"));
    }

    #[test]
    fn resolve_voice_priority() {
        let manifest = supertonic_manifest();
        // no request, no default -> first voice
        assert_eq!(resolve_voice(&manifest, None, None), "F1");
        // saved default wins over first
        assert_eq!(resolve_voice(&manifest, Some("M3"), None), "M3");
        // paragraph request wins over default
        assert_eq!(resolve_voice(&manifest, Some("M3"), Some("F5")), "F5");
        // unknown request falls back to default, then first
        assert_eq!(resolve_voice(&manifest, Some("M3"), Some("NOPE")), "M3");
        assert_eq!(resolve_voice(&manifest, Some("NOPE"), Some("NOPE")), "F1");
    }

    #[test]
    fn list_voices_marks_default_and_availability() {
        let manifest = supertonic_manifest();
        let dir = std::env::temp_dir().join(format!("lips-voices-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("F1.json"), "{}").unwrap();
        std::fs::write(dir.join("M3.json"), "{}").unwrap();

        let voices = list_voices(&manifest, &dir, Some("M3"));
        assert_eq!(voices.len(), 10);
        let m3 = voices.iter().find(|v| v.id == "M3").unwrap();
        assert!(m3.is_default);
        assert!(m3.is_available);
        assert_eq!(m3.gender.as_deref(), Some("male"));
        let f2 = voices.iter().find(|v| v.id == "F2").unwrap();
        assert!(!f2.is_available, "style file missing on disk");
        assert!(!f2.is_default);

        // Without a saved default the first voice is presented as default.
        let voices = list_voices(&manifest, &dir, None);
        assert!(voices[0].is_default);
        assert_eq!(voices[0].id, "F1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn supertonic_catalog_voices_are_multilingual() {
        let engine = CATALOG.iter().find(|e| e.id == "supertonic-3").unwrap();
        assert_eq!(engine.voices.len(), 10);
        assert!(engine.voices.iter().all(|v| v.language == "multi"));
    }
}
