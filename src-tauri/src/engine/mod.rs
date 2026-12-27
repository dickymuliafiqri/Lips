//! Engine layer: a small trait every TTS family implements, plus the registry
//! that turns a model folder on disk into a usable engine instance.

pub mod audio;
pub mod catalog;
pub mod manifest;
pub mod phonemize;
pub mod piper;
pub mod speech_text;
pub mod store;
pub mod supertonic;
pub mod voice;

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::Serialize;

use manifest::EngineManifest;

/// Error type shared by every engine adapter.
#[derive(Debug)]
pub struct EngineError(pub String);

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EngineError {}

impl From<std::io::Error> for EngineError {
    fn from(value: std::io::Error) -> Self {
        EngineError(format!("io: {value}"))
    }
}

pub type EngineResult<T> = Result<T, EngineError>;

pub fn engine_err(msg: impl Into<String>) -> EngineError {
    EngineError(msg.into())
}

/// One selectable voice of an engine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub language: String,
    pub gender: Option<String>,
    pub sample_path: Option<String>,
}

/// Sampling effort for one synthesis call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    /// Multiplier applied to the model's own sampling noise scales.
    pub fn noise_scale(self) -> f32 {
        match self {
            Effort::Low => 0.75,
            Effort::Medium => 1.0,
            Effort::High => 1.35,
        }
    }
}

/// Everything an adapter needs for one synthesis call.
#[derive(Debug, Clone)]
pub struct SynthRequest {
    pub text: String,
    pub voice_id: String,
    pub speed: f32,
    pub out_path: PathBuf,
    pub effort: Effort,
}

impl SynthRequest {
    /// Base constructor with default effort.
    pub fn new(text: impl Into<String>, voice_id: impl Into<String>, speed: f32, out_path: PathBuf) -> Self {
        Self {
            text: text.into(),
            voice_id: voice_id.into(),
            speed,
            out_path,
            effort: Effort::Medium,
        }
    }
}

/// What the adapter produced.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SynthResult {
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub out_path: PathBuf,
}

/// Contract for every TTS family (piper, kokoro, pocket, ...).
pub trait TtsEngine: Send + Sync {
    fn id(&self) -> &str;
    fn languages(&self) -> Vec<&'static str>;
    fn voices(&self) -> Vec<VoiceInfo>;
    fn synth(&self, req: SynthRequest) -> EngineResult<SynthResult>;
}

/// Builds an engine from an installed manifest folder.
pub type EngineFactory = fn(&EngineManifest, &Path) -> EngineResult<Box<dyn TtsEngine>>;

/// Maps a manifest `family` to the adapter that can load it.
#[derive(Default)]
pub struct EngineRegistry {
    factories: Vec<(String, EngineFactory)>,
}

impl EngineRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registry with every adapter compiled into this build.
    pub fn builtin() -> Self {
        let mut registry = Self::new();
        registry.register("piper", piper::PiperEngine::create);
        registry.register("supertonic", supertonic::SupertonicEngine::create);
        registry
    }

    pub fn register(&mut self, family: impl Into<String>, factory: EngineFactory) {
        self.factories.push((family.into(), factory));
    }

    pub fn supports(&self, family: &str) -> bool {
        self.factories.iter().any(|(f, _)| f == family)
    }

    /// Loads the engine described by `manifest`, reading its files from `dir`.
    pub fn load(&self, manifest: &EngineManifest, dir: &Path) -> EngineResult<Box<dyn TtsEngine>> {
        let factory = self
            .factories
            .iter()
            .find(|(family, _)| family == &manifest.family)
            .map(|(_, factory)| *factory)
            .ok_or_else(|| engine_err(format!("unsupported engine family: {}", manifest.family)))?;
        factory(manifest, dir)
    }
}

/// Keeps at most one engine loaded at a time; reloads only when the engine id
/// changes, matching the single-engine memory budget from the plan.
pub struct EngineLoader {
    pub registry: EngineRegistry,
    pub current: Mutex<Option<(String, Box<dyn TtsEngine>)>>,
}

impl EngineLoader {
    pub fn new(registry: EngineRegistry) -> Self {
        Self {
            registry,
            current: Mutex::new(None),
        }
    }

    /// Loads the engine if it is not the one currently in memory.
    pub fn ensure_loaded(&self, manifest: &EngineManifest, dir: &Path) -> EngineResult<()> {
        let mut guard = self
            .current
            .lock()
            .map_err(|_| engine_err("engine loader poisoned"))?;
        let needs_load = match guard.as_ref() {
            Some((id, _)) => id != &manifest.id,
            None => true,
        };
        if needs_load {
            let started = std::time::Instant::now();
            let engine = self.registry.load(manifest, dir)?;
            crate::logging::with_context(
                crate::logging::Level::Notice,
                "lips::engine",
                "engine loaded",
                serde_json::json!({
                    "engineId": manifest.id, "family": manifest.family,
                    "dir": dir.to_string_lossy(),
                    "elapsedMs": started.elapsed().as_millis() as u64,
                }),
            );
            *guard = Some((manifest.id.clone(), engine));
        }
        Ok(())
    }

    /// Runs `f` with the engine for `manifest`, loading it first if needed.
    pub fn with_engine<R>(
        &self,
        manifest: &EngineManifest,
        dir: &Path,
        f: impl FnOnce(&dyn TtsEngine) -> EngineResult<R>,
    ) -> EngineResult<R> {
        let mut guard = self
            .current
            .lock()
            .map_err(|_| engine_err("engine loader poisoned"))?;
        let needs_load = match guard.as_ref() {
            Some((id, _)) => id != &manifest.id,
            None => true,
        };
        if needs_load {
            let started = std::time::Instant::now();
            let engine = self.registry.load(manifest, dir)?;
            crate::logging::with_context(
                crate::logging::Level::Notice,
                "lips::engine",
                "engine loaded",
                serde_json::json!({
                    "engineId": manifest.id, "family": manifest.family,
                    "dir": dir.to_string_lossy(),
                    "elapsedMs": started.elapsed().as_millis() as u64,
                }),
            );
            *guard = Some((manifest.id.clone(), engine));
        }
        let engine = &guard.as_ref().expect("engine loaded above").1;
        let started = std::time::Instant::now();
        let result = f(engine.as_ref());
        match &result {
            Err(err) => crate::logging::with_context(
                crate::logging::Level::Error,
                "lips::engine",
                "engine call failed",
                serde_json::json!({
                    "engineId": manifest.id, "error": err.0,
                    "elapsedMs": started.elapsed().as_millis() as u64,
                }),
            ),
            Ok(_) => crate::logging::with_context(
                crate::logging::Level::Debug,
                "lips::engine",
                "engine call finished",
                serde_json::json!({
                    "engineId": manifest.id,
                    "elapsedMs": started.elapsed().as_millis() as u64,
                }),
            ),
        }
        result
    }

    /// Runs `f` with the engine already in memory (call `ensure_loaded` first).
    pub fn with_loaded<R>(&self, f: impl FnOnce(&dyn TtsEngine) -> EngineResult<R>) -> EngineResult<R> {
        let guard = self
            .current
            .lock()
            .map_err(|_| engine_err("engine loader poisoned"))?;
        let engine = &guard
            .as_ref()
            .ok_or_else(|| engine_err("no engine loaded"))?
            .1;
        f(engine.as_ref())
    }

    pub fn loaded_id(&self) -> Option<String> {
        self.current
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|(id, _)| id.clone()))
    }

    /// Drops the loaded engine (used after a model is deleted).
    pub fn unload(&self) {
        if let Ok(mut guard) = self.current.lock() {
            if let Some((id, _)) = guard.take() {
                crate::logging::with_context(
                    crate::logging::Level::Info,
                    "lips::engine",
                    "engine unloaded",
                    serde_json::json!({ "engineId": id }),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::manifest::{EngineFilePaths, EngineOptions, EngineVoice};

    fn manifest(family: &str) -> EngineManifest {
        EngineManifest {
            id: "test-engine".into(),
            name: "Test".into(),
            family: family.into(),
            languages: vec!["id".into()],
            voices: vec![EngineVoice {
                id: "speaker_0".into(),
                name: "Default".into(),
                language: "id".into(),
                gender: None,
            }],
            sample_rate: 22050,
            files: EngineFilePaths {
                model: "model.onnx".into(),
                config: "model.onnx.json".into(),
            },
            options: EngineOptions { speed: true },
        }
    }

    #[test]
    fn registry_reports_supported_families() {
        let registry = EngineRegistry::builtin();
        assert!(registry.supports("piper"));
        assert!(registry.supports("supertonic"));
        assert!(!registry.supports("kokoro"));
    }

    #[test]
    fn unknown_family_is_an_error() {
        let registry = EngineRegistry::builtin();
        let Err(err) = registry.load(&manifest("kokoro"), Path::new(".")) else {
            panic!("kokoro is not registered yet");
        };
        assert!(err.0.contains("unsupported engine family"));
    }
}
