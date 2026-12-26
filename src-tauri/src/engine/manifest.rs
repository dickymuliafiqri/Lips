//! `engine.json` manifest (PLAN.md section 8) and the Piper `.onnx.json` config.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const MANIFEST_FILE: &str = "engine.json";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EngineVoice {
    pub id: String,
    pub name: String,
    pub language: String,
    /// Aliased: `gender` is a Rust keyword in trait contexts only, but we keep
    /// the field explicit for serde round-tripping.
    #[serde(default)]
    pub gender: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EngineFilePaths {
    pub model: String,
    pub config: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EngineOptions {
    #[serde(default)]
    pub speed: bool,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self { speed: true }
    }
}

/// On-disk `engine.json` in `app_data_dir/engines/<engine_id>/engine.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EngineManifest {
    pub id: String,
    pub name: String,
    pub family: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub voices: Vec<EngineVoice>,
    pub sample_rate: u32,
    pub files: EngineFilePaths,
    #[serde(default)]
    pub options: EngineOptions,
}

impl EngineManifest {
    pub fn model_path(&self, dir: &Path) -> std::path::PathBuf {
        dir.join(&self.files.model)
    }

    pub fn config_path(&self, dir: &Path) -> std::path::PathBuf {
        dir.join(&self.files.config)
    }

    pub fn read(dir: &Path) -> Result<Self, String> {
        let path = dir.join(MANIFEST_FILE);
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
    }

    pub fn write(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        let path = dir.join(MANIFEST_FILE);
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))
    }
}

/// Subset of the Piper model config (`.onnx.json`) that inference needs.
#[derive(Debug, Clone, Deserialize)]
pub struct PiperConfig {
    pub audio: PiperAudioConfig,
    #[serde(default)]
    pub espeak: PiperEspeakConfig,
    #[serde(default)]
    pub inference: PiperInferenceConfig,
    #[serde(default)]
    pub phoneme_type: Option<String>,
    #[serde(default)]
    pub num_speakers: u32,
    #[serde(default)]
    pub phoneme_id_map: HashMap<String, Vec<i64>>,
    #[serde(default)]
    pub speaker_id_map: HashMap<String, i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PiperAudioConfig {
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PiperEspeakConfig {
    #[serde(default)]
    pub voice: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PiperInferenceConfig {
    pub noise_scale: f32,
    pub length_scale: f32,
    pub noise_w: f32,
}

impl Default for PiperInferenceConfig {
    fn default() -> Self {
        Self {
            noise_scale: 0.667,
            length_scale: 1.0,
            noise_w: 0.8,
        }
    }
}

impl PiperConfig {
    pub fn read(path: &Path) -> Result<Self, String> {
        let raw =
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
    }

    pub fn sample_rate(&self) -> u32 {
        self.audio.sample_rate
    }

    /// Infers a coarse family code for the espeak voice: `"id"` or `"en"`.
    pub fn language_family(&self) -> &'static str {
        let voice = self.espeak.voice.to_ascii_lowercase();
        if voice.starts_with("id") {
            "id"
        } else if voice.starts_with("en") {
            "en"
        } else if voice.is_empty() {
            "id"
        } else {
            "en"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_piper_config() {
        let json = r#"{
            "audio": { "sample_rate": 22050, "quality": "medium" },
            "espeak": { "voice": "id" },
            "inference": { "noise_scale": 0.5, "length_scale": 1.0, "noise_w": 0.333 },
            "phoneme_type": "espeak",
            "num_speakers": 1,
            "phoneme_id_map": { "_": [0], "^": [1], "a": [14], " ": [3] },
            "speaker_id_map": {}
        }"#;
        let cfg: PiperConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.sample_rate(), 22050);
        assert_eq!(cfg.phoneme_id_map["a"], vec![14]);
        assert_eq!(cfg.inference.noise_w, 0.333);
        assert_eq!(cfg.language_family(), "id");
    }

    #[test]
    fn manifest_round_trips() {
        let m = EngineManifest {
            id: "piper-id_ID-news_tts-medium".into(),
            name: "Piper Indonesian (news_tts)".into(),
            family: "piper".into(),
            languages: vec!["id".into()],
            voices: vec![EngineVoice {
                id: "speaker_0".into(),
                name: "Default".into(),
                language: "id".into(),
                gender: None,
            }],
            sample_rate: 22050,
            files: EngineFilePaths {
                model: "id_ID-news_tts-medium.onnx".into(),
                config: "id_ID-news_tts-medium.onnx.json".into(),
            },
            options: EngineOptions { speed: true },
        };
        let json = serde_json::to_string(&m).unwrap();
        let back: EngineManifest = serde_json::from_str(&json).unwrap();
        assert_eq!(m, back);
    }
}
