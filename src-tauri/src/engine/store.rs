//! On-disk engine storage and the DB rows that mirror it.
//!
//! Layout: `app_data_dir/engines/<engine_id>/`
//!   engine.json
//!   <model>.onnx
//!   <model>.onnx.json

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;

use super::catalog::{CatalogEngine, CatalogVoice};
use super::manifest::{EngineFilePaths, EngineManifest, EngineOptions, EngineVoice, MANIFEST_FILE};

pub fn engines_root(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("engines")
}

pub fn engine_dir(app_data_dir: &Path, engine_id: &str) -> PathBuf {
    engines_root(app_data_dir).join(engine_id)
}

pub fn audio_root(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("audio")
}

/// Builds the manifest for a catalog entry (PLAN.md section 8 shape).
pub fn manifest_for(engine: &CatalogEngine) -> EngineManifest {
    EngineManifest {
        id: engine.id.to_string(),
        name: engine.name.to_string(),
        family: engine.family.to_string(),
        languages: engine.languages.iter().map(|s| s.to_string()).collect(),
        voices: engine.voices.iter().map(voice_from_catalog).collect(),
        sample_rate: engine.sample_rate,
        files: EngineFilePaths {
            model: CatalogEngine::file_name(engine.model_path).to_string(),
            config: CatalogEngine::file_name(engine.config_path).to_string(),
        },
        options: EngineOptions { speed: true },
    }
}

fn voice_from_catalog(voice: &CatalogVoice) -> EngineVoice {
    EngineVoice {
        id: voice.id.to_string(),
        name: voice.name.to_string(),
        language: voice.language.to_string(),
        gender: voice.gender.map(|s| s.to_string()),
    }
}

/// True when a folder holds a readable manifest and both referenced files.
pub fn is_installed(app_data_dir: &Path, engine_id: &str) -> bool {
    let dir = engine_dir(app_data_dir, engine_id);
    match EngineManifest::read(&dir) {
        Ok(manifest) => {
            manifest.model_path(&dir).exists() && manifest.config_path(&dir).exists()
        }
        Err(_) => false,
    }
}

/// Lists installed manifests by scanning `engines/<id>/engine.json`.
pub fn list_installed_manifests(app_data_dir: &Path) -> Vec<EngineManifest> {
    let root = engines_root(app_data_dir);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if entry.path().join(MANIFEST_FILE).exists() {
            if let Ok(manifest) = EngineManifest::read(&entry.path()) {
                out.push(manifest);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Info shown in the Models view for an installed engine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledEngine {
    pub id: String,
    pub name: String,
    pub family: String,
    pub languages: Vec<String>,
    pub voices: Vec<EngineVoice>,
    pub sample_rate: u32,
    pub model_dir: String,
    pub installed_at: Option<i64>,
    pub is_default: bool,
    pub size_bytes: u64,
}

pub fn dir_size_bytes(dir: &Path) -> u64 {
    fn walk(dir: &Path, total: &mut u64) {
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(meta) = entry.metadata() else { continue };
                if meta.is_dir() {
                    walk(&path, total);
                } else {
                    *total += meta.len();
                }
            }
        }
    }
    let mut total = 0;
    walk(dir, &mut total);
    total
}

/// Inserts/updates the `engines` and `voices` rows for an installed manifest.
pub fn upsert_engine_rows(
    conn: &Connection,
    manifest: &EngineManifest,
    dir: &Path,
    is_default: bool,
) -> Result<(), String> {
    let now = chrono::Utc::now().timestamp_millis();
    let languages = serde_json::to_string(&manifest.languages).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO engines (id, name, family, languages, model_dir, installed_at, is_default)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            family = excluded.family,
            languages = excluded.languages,
            model_dir = excluded.model_dir,
            installed_at = excluded.installed_at,
            is_default = CASE WHEN excluded.is_default = 1 THEN 1 ELSE engines.is_default END",
        rusqlite::params![
            manifest.id,
            manifest.name,
            manifest.family,
            languages,
            dir.to_string_lossy().to_string(),
            now,
            if is_default { 1i64 } else { 0i64 }
        ],
    )
    .map_err(|e| format!("insert engine row: {e}"))?;

    conn.execute(
        "DELETE FROM voices WHERE engine_id = ?1",
        rusqlite::params![manifest.id],
    )
    .map_err(|e| format!("clear voices: {e}"))?;

    for voice in &manifest.voices {
        let voice_id = format!("{}/{}", manifest.id, voice.id);
        conn.execute(
            "INSERT INTO voices (id, engine_id, name, language, gender, sample_path, meta)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL)",
            rusqlite::params![
                voice_id,
                manifest.id,
                voice.name,
                voice.language,
                voice.gender
            ],
        )
        .map_err(|e| format!("insert voice row: {e}"))?;
    }
    Ok(())
}

/// Removes the DB rows for an engine (voices cascade, but delete explicitly
/// in case foreign keys are off on the connection).
pub fn delete_engine_rows(conn: &Connection, engine_id: &str) -> Result<(), String> {
    conn.execute("DELETE FROM voices WHERE engine_id = ?1", rusqlite::params![engine_id])
        .map_err(|e| format!("delete voices: {e}"))?;
    conn.execute("DELETE FROM engines WHERE id = ?1", rusqlite::params![engine_id])
        .map_err(|e| format!("delete engine: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::catalog::CATALOG;

    #[test]
    fn manifest_follows_plan_shape() {
        let manifest = manifest_for(&CATALOG[0]);
        assert_eq!(manifest.id, "piper-id_ID-news_tts-medium");
        assert_eq!(manifest.family, "piper");
        assert_eq!(manifest.sample_rate, 22050);
        assert_eq!(manifest.files.model, "id_ID-news_tts-medium.onnx");
        assert_eq!(manifest.files.config, "id_ID-news_tts-medium.onnx.json");
        assert_eq!(manifest.voices[0].id, "speaker_0");
        assert!(manifest.options.speed);
        let json = serde_json::to_value(&manifest).unwrap();
        assert_eq!(json["languages"][0], "id");
        assert!(json["files"]["model"].is_string());
    }

    #[test]
    fn engine_dir_layout() {
        let root = Path::new("C:/data");
        assert_eq!(
            engine_dir(root, "piper-en_US-lessac-medium"),
            PathBuf::from("C:/data/engines/piper-en_US-lessac-medium")
        );
        assert_eq!(audio_root(root), PathBuf::from("C:/data/audio"));
    }

    #[test]
    fn missing_dir_is_not_installed() {
        let root = std::env::temp_dir().join("lips-store-not-installed");
        assert!(!is_installed(&root, "piper-id_ID-news_tts-medium"));
    }

    #[test]
    fn db_rows_round_trip() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("../../migrations/schema.sql")).unwrap();
        let manifest = manifest_for(&CATALOG[0]);
        let dir = Path::new("C:/data/engines/piper-id_ID-news_tts-medium");
        upsert_engine_rows(&conn, &manifest, dir, true).unwrap();

        let (name, default): (String, i64) = conn
            .query_row("SELECT name, is_default FROM engines WHERE id = ?1", [&manifest.id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(name, "Piper Indonesian (news_tts)");
        assert_eq!(default, 1);

        let voice_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM voices WHERE engine_id = ?1", [&manifest.id], |r| r.get(0))
            .unwrap();
        assert_eq!(voice_count, 1);

        let voice_id: String = conn
            .query_row("SELECT id FROM voices WHERE engine_id = ?1", [&manifest.id], |r| r.get(0))
            .unwrap();
        assert_eq!(voice_id, "piper-id_ID-news_tts-medium/speaker_0");

        delete_engine_rows(&conn, &manifest.id).unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM engines", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
        let voices: i64 = conn.query_row("SELECT COUNT(*) FROM voices", [], |r| r.get(0)).unwrap();
        assert_eq!(voices, 0);
    }
}
