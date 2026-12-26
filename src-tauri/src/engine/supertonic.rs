//! Supertonic 3 adapter (Supertone, OpenRAIL-M): 4 ONNX graphs running
//! sequentially on ONNX Runtime:
//!
//! 1. `duration_predictor.onnx`: text ids + style → duration (seconds)
//! 2. `text_encoder.onnx`:      text ids + style → text embedding
//! 3. `vector_estimator.onnx`:  iterative flow-matching denoising of the latent
//! 4. `vocoder.onnx`:           latent → 44.1 kHz waveform
//!
//! Model files live flat in the engine folder (see `catalog.rs`):
//! `tts.json`, `unicode_indexer.json`, `duration_predictor.onnx`,
//! `text_encoder.onnx`, `vector_estimator.onnx`, `vocoder.onnx`, and one
//! `voice_styles/<id>.json` per preset voice (stored as `<id>.json`).
//!
//! The algorithm mirrors the reference Python implementation
//! (`supertone-inc/supertonic`, `py/helper.py`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ort::{
    environment::Environment,
    ep,
    session::{Session, SessionOutputs},
    value::Tensor,
};
use serde::Deserialize;
use serde_json::Value;

use super::{
    audio,
    engine_err,
    manifest::EngineManifest,
    Effort, EngineResult, SynthRequest, SynthResult, TtsEngine, VoiceInfo,
};

const DURATION_PREDICTOR: &str = "duration_predictor.onnx";
const TEXT_ENCODER: &str = "text_encoder.onnx";
const VECTOR_ESTIMATOR: &str = "vector_estimator.onnx";
const VOCODER: &str = "vocoder.onnx";
const UNICODE_INDEXER: &str = "unicode_indexer.json";

fn environment() -> EngineResult<Environment> {
    static ENV: std::sync::OnceLock<Option<Environment>> = std::sync::OnceLock::new();
    ENV.get_or_init(|| {
        ort::init()
            .with_name("lips")
            .with_execution_providers([ep::CPU::default().build()])
            .build()
            .ok()
    })
    .clone()
    .ok_or_else(|| engine_err("failed to initialize ONNX Runtime environment"))
}

/// Subset of `tts.json` needed at runtime.
#[derive(Debug, Clone, Deserialize)]
pub struct SupertonicConfig {
    pub ttl: TtlConfig,
    pub ae: AeConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TtlConfig {
    pub latent_dim: usize,
    pub chunk_compress_factor: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AeConfig {
    pub sample_rate: u32,
    pub base_chunk_size: usize,
}

impl SupertonicConfig {
    pub fn read(path: &Path) -> Result<Self, String> {
        let raw =
            std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))
    }

    pub fn latent_dim(&self) -> usize {
        self.ttl.latent_dim * self.ttl.chunk_compress_factor
    }

    pub fn chunk_size(&self) -> usize {
        self.ae.base_chunk_size * self.ttl.chunk_compress_factor
    }

    pub fn sample_rate(&self) -> u32 {
        self.ae.sample_rate
    }
}

/// One voice preset JSON (`F1.json` … `M5.json`).
#[derive(Debug, Clone)]
pub struct VoiceStyle {
    pub ttl: Vec<f32>,
    pub ttl_shape: [usize; 3],
    pub dp: Vec<f32>,
    pub dp_shape: [usize; 3],
}

#[derive(Debug, Deserialize)]
struct RawStyleTensor {
    dims: Vec<usize>,
    data: Value,
}

#[derive(Debug, Deserialize)]
struct RawVoiceStyle {
    style_ttl: RawStyleTensor,
    style_dp: RawStyleTensor,
}

fn flatten_numbers(value: &Value, out: &mut Vec<f32>) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                flatten_numbers(item, out);
            }
        }
        Value::Number(n) => {
            if let Some(v) = n.as_f64() {
                out.push(v as f32);
            }
        }
        _ => {}
    }
}

fn shape3(dims: &[usize]) -> EngineResult<[usize; 3]> {
    match dims {
        [a, b, c] => Ok([*a, *b, *c]),
        other => Err(engine_err(format!("expected rank-3 style tensor, got {other:?}"))),
    }
}

impl VoiceStyle {
    pub fn read(path: &Path) -> EngineResult<Self> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| engine_err(format!("read {}: {e}", path.display())))?;
        let parsed: RawVoiceStyle = serde_json::from_str(&raw)
            .map_err(|e| engine_err(format!("parse {}: {e}", path.display())))?;
        let mut ttl = Vec::new();
        flatten_numbers(&parsed.style_ttl.data, &mut ttl);
        let mut dp = Vec::new();
        flatten_numbers(&parsed.style_dp.data, &mut dp);
        let ttl_shape = shape3(&parsed.style_ttl.dims)?;
        let dp_shape = shape3(&parsed.style_dp.dims)?;
        if ttl.len() != ttl_shape.iter().product::<usize>() {
            return Err(engine_err("style_ttl data size does not match dims"));
        }
        if dp.len() != dp_shape.iter().product::<usize>() {
            return Err(engine_err("style_dp data size does not match dims"));
        }
        Ok(Self {
            ttl,
            ttl_shape,
            dp,
            dp_shape,
        })
    }
}

/// Reference implementation's text cleanup plus the `<lang>` wrapper.
pub fn preprocess_text(text: &str, lang: &str) -> String {
    let mut t = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        match ch {
            '–' | '‑' | '—' => t.push('-'),
            '_' => t.push(' '),
            '\u{201c}' | '\u{201d}' => t.push('"'),
            '\u{2018}' | '\u{2019}' | '´' | '`' => t.push('\''),
            '[' | ']' | '|' | '/' | '#' | '→' | '←' => t.push(' '),
            c if c.is_control() => {}
            c => t.push(c),
        }
    }
    // Collapse whitespace.
    let collapsed: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text_clean = collapsed;
    if text_clean.is_empty() {
        return String::new();
    }
    let ends_with_punct = matches!(
        text_clean.chars().last(),
        Some('.' | '!' | '?' | ';' | ':' | ',' | '\'' | '"' | ')' | ']' | '}' | '…')
    );
    if !ends_with_punct {
        text_clean.push('.');
    }
    format!("<{lang}>{text_clean}</{lang}>")
}

/// Maps characters through the model's unicode indexer. Characters the
/// indexer does not know are dropped.
pub fn text_to_ids(text: &str, indexer: &[i32]) -> Vec<i64> {
    text.chars()
        .filter_map(|c| indexer.get(c as usize).copied())
        .filter(|id| *id >= 0)
        .map(|id| id as i64)
        .collect()
}

/// Very small language heuristic for the two languages Lips targets.
pub fn detect_lang(text: &str) -> &'static str {
    let lower = format!(" {} ", text.to_lowercase());
    const ID_WORDS: &[&str] = &[
        " yang ", " dan ", " di ", " ke ", " dari ", " ini ", " itu ", " tidak ", " dengan ",
        " untuk ", " pada ", " adalah ", " saya ", " aku ", " kamu ", " dia ", " mereka ",
        " sudah ", " belum ", " akan ", " bisa ", " ada ", " juga ", " karena ", " tetapi ",
    ];
    const EN_WORDS: &[&str] = &[
        " the ", " and ", " of ", " to ", " in ", " is ", " was ", " that ", " it ", " with ",
        " for ", " not ", " you ", " he ", " she ", " they ", " were ", " have ", " had ",
        " but ", " this ", " from ",
    ];
    let id_score = ID_WORDS.iter().filter(|w| lower.contains(**w)).count();
    let en_score = EN_WORDS.iter().filter(|w| lower.contains(**w)).count();
    if id_score >= en_score { "id" } else { "en" }
}

/// Deterministic normal noise (splitmix64 + Box-Muller) so the same text +
/// seed gives the same audio.
pub fn gaussian_noise(len: usize, seed: u64) -> Vec<f32> {
    let mut state = seed.wrapping_add(0x9e3779b97f4a7c15);
    let mut next_u64 = || {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    };
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        let u1 = ((next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
        let u2 = ((next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
        let r = (-2.0 * u1.ln()).sqrt();
        let theta = 2.0 * std::f64::consts::PI * u2;
        out.push((r * theta.cos()) as f32);
        if out.len() < len {
            out.push((r * theta.sin()) as f32);
        }
    }
    out
}

/// Latent length for a duration in seconds, plus the binary latent mask.
pub fn latent_layout(duration_sec: f32, sample_rate: u32, chunk_size: usize) -> (usize, usize, Vec<f32>) {
    let wav_len = (duration_sec * sample_rate as f32) as usize;
    let latent_len = (wav_len + chunk_size - 1) / chunk_size;
    let latent_len = latent_len.max(1);
    let mask = vec![1.0f32; latent_len];
    (wav_len, latent_len, mask)
}

/// Total denoising steps for each effort level.
pub fn steps_for(effort: Effort) -> usize {
    match effort {
        Effort::Low => 4,
        Effort::Medium => 6,
        Effort::High => 10,
    }
}

pub struct SupertonicEngine {
    manifest: EngineManifest,
    config: SupertonicConfig,
    indexer: Vec<i32>,
    voices: HashMap<String, VoiceStyle>,
    ensemble: Mutex<Ensemble>,
}

struct Ensemble {
    duration_predictor: Session,
    text_encoder: Session,
    vector_estimator: Session,
    vocoder: Session,
}

impl SupertonicEngine {
    pub fn create(manifest: &EngineManifest, dir: &Path) -> EngineResult<Box<dyn TtsEngine>> {
        Self::load(manifest, dir).map(|e| Box::new(e) as Box<dyn TtsEngine>)
    }

    pub fn load(manifest: &EngineManifest, dir: &Path) -> EngineResult<Self> {
        let config_path = manifest.config_path(dir);
        let config = SupertonicConfig::read(&config_path).map_err(engine_err)?;

        let indexer_path = dir.join(UNICODE_INDEXER);
        let indexer_raw = std::fs::read_to_string(&indexer_path)
            .map_err(|e| engine_err(format!("read {}: {e}", indexer_path.display())))?;
        let indexer: Vec<i32> = serde_json::from_str(&indexer_raw)
            .map_err(|e| engine_err(format!("parse {}: {e}", indexer_path.display())))?;

        let mut voices = HashMap::new();
        for voice in &manifest.voices {
            let path = dir.join(format!("{}.json", voice.id));
            if !path.exists() {
                continue;
            }
            voices.insert(voice.id.clone(), VoiceStyle::read(&path)?);
        }
        if voices.is_empty() {
            return Err(engine_err("no voice style files found in engine folder"));
        }

        let env = environment()?;
        let load_session = |name: &str| -> EngineResult<Session> {
            let path = dir.join(name);
            if !path.exists() {
                return Err(engine_err(format!("model file missing: {}", path.display())));
            }
            let mut builder = Session::builder(&env)
                .map_err(|e| engine_err(format!("session builder: {e}")))?
                .with_execution_providers([ep::CPU::default().build()])
                .map_err(|e| engine_err(format!("session builder: {e}")))?;
            builder
                .commit_from_file(&path)
                .map_err(|e| engine_err(format!("load {name}: {e}")))
        };

        let ensemble = Ensemble {
            duration_predictor: load_session(DURATION_PREDICTOR)?,
            text_encoder: load_session(TEXT_ENCODER)?,
            vector_estimator: load_session(VECTOR_ESTIMATOR)?,
            vocoder: load_session(VOCODER)?,
        };

        Ok(Self {
            manifest: manifest.clone(),
            config,
            indexer,
            voices,
            ensemble: Mutex::new(ensemble),
        })
    }

    fn style_for(&self, voice_id: &str) -> EngineResult<&VoiceStyle> {
        if let Some(style) = self.voices.get(voice_id) {
            return Ok(style);
        }
        self.voices
            .values()
            .next()
            .ok_or_else(|| engine_err("no voice styles loaded"))
    }

    /// Runs the full pipeline for one sentence. Returns float samples at
    /// `config.sample_rate()`.
    fn infer_sentence(
        &self,
        text: &str,
        lang: &str,
        voice_id: &str,
        speed: f32,
        effort: Effort,
    ) -> EngineResult<Vec<f32>> {
        let style = self.style_for(voice_id)?;
        let processed = preprocess_text(text, lang);
        if processed.is_empty() {
            return Err(engine_err("nothing to synthesize"));
        }
        let ids = text_to_ids(&processed, &self.indexer);
        if ids.is_empty() {
            return Err(engine_err("no speakable tokens after filtering"));
        }

        let text_len = ids.len();
        let sample_rate = self.config.sample_rate();
        let seed = ids
            .iter()
            .fold(0x517cc1b727220a95u64, |acc, id| acc.wrapping_mul(31).wrapping_add(*id as u64));
        let mut ensemble = self
            .ensemble
            .lock()
            .map_err(|_| engine_err("supertonic session poisoned"))?;

        let text_ids = Tensor::from_array(([1usize, text_len], ids))
            .map_err(|e| engine_err(format!("text_ids tensor: {e}")))?;
        let text_mask =
            Tensor::from_array(([1usize, 1usize, text_len], vec![1.0f32; text_len]))
                .map_err(|e| engine_err(format!("text_mask tensor: {e}")))?;
        let style_dp = Tensor::from_array((
            [style.dp_shape[0], style.dp_shape[1], style.dp_shape[2]],
            style.dp.clone(),
        ))
        .map_err(|e| engine_err(format!("style_dp tensor: {e}")))?;

        // 1. Duration predictor
        let dp_outputs: SessionOutputs<'_> = ensemble
            .duration_predictor
            .run(ort::inputs![
                "text_ids" => text_ids,
                "style_dp" => style_dp,
                "text_mask" => text_mask
            ])
            .map_err(|e| engine_err(format!("duration predictor: {e}")))?;
        let duration_value = dp_outputs
            .get("duration")
            .ok_or_else(|| engine_err("duration predictor returned no 'duration'"))?;
        let (_shape, duration_data) = duration_value
            .try_extract_tensor::<f32>()
            .map_err(|e| engine_err(format!("extract duration: {e}")))?;
        let mut duration = duration_data.first().copied().unwrap_or(0.0);
        drop(dp_outputs);
        let speed = if speed.is_finite() && speed > 0.1 { speed } else { 1.05 };
        duration /= speed;
        if !duration.is_finite() || duration <= 0.0 {
            return Err(engine_err("model predicted an empty duration"));
        }

        // 2. Text encoder (needs text_ids again, so rebuild it)
        let text_ids2 = Tensor::from_array(([1usize, text_len], {
            let mut clone = Vec::with_capacity(text_len);
            for ch in processed.chars() {
                if let Some(id) = self.indexer.get(ch as usize) {
                    if *id >= 0 {
                        clone.push(*id as i64);
                    }
                }
            }
            clone
        }))
        .map_err(|e| engine_err(format!("text_ids tensor: {e}")))?;
        let text_mask2 =
            Tensor::from_array(([1usize, 1usize, text_len], vec![1.0f32; text_len]))
                .map_err(|e| engine_err(format!("text_mask tensor: {e}")))?;
        let style_ttl2 = Tensor::from_array((
            [style.ttl_shape[0], style.ttl_shape[1], style.ttl_shape[2]],
            style.ttl.clone(),
        ))
        .map_err(|e| engine_err(format!("style_ttl tensor: {e}")))?;
        let enc_outputs: SessionOutputs<'_> = ensemble
            .text_encoder
            .run(ort::inputs![
                "text_ids" => text_ids2,
                "style_ttl" => style_ttl2,
                "text_mask" => text_mask2
            ])
            .map_err(|e| engine_err(format!("text encoder: {e}")))?;
        let emb_value = enc_outputs
            .get("text_emb")
            .ok_or_else(|| engine_err("text encoder returned no 'text_emb'"))?;
        let (emb_shape, emb_data) = emb_value
            .try_extract_tensor::<f32>()
            .map_err(|e| engine_err(format!("extract text_emb: {e}")))?;
        let emb_dims: Vec<usize> = emb_shape.iter().map(|d| *d as usize).collect();
        let text_emb = emb_data.to_vec();
        drop(enc_outputs);

        // 3. Iterative denoising
        let (wav_len, latent_len, latent_mask) =
            latent_layout(duration, sample_rate, self.config.chunk_size());
        let latent_dim = self.config.latent_dim();
        let noise = gaussian_noise(latent_dim * latent_len, seed);
        let mut latent: Vec<f32> = noise
            .iter()
            .enumerate()
            .map(|(i, v)| v * latent_mask[i % latent_len])
            .collect();

        let total_steps = steps_for(effort) as f32;
        for step in 0..total_steps as usize {
            let noisy = Tensor::from_array(
                ([1usize, latent_dim, latent_len], latent.clone()),
            )
            .map_err(|e| engine_err(format!("noisy_latent tensor: {e}")))?;
            let emb = Tensor::from_array(
                (
                    [emb_dims[0], emb_dims[1], emb_dims[2]],
                    text_emb.clone(),
                ),
            )
            .map_err(|e| engine_err(format!("text_emb tensor: {e}")))?;
            let sttl = Tensor::from_array((
                [style.ttl_shape[0], style.ttl_shape[1], style.ttl_shape[2]],
                style.ttl.clone(),
            ))
            .map_err(|e| engine_err(format!("style_ttl tensor: {e}")))?;
            let tmask =
                Tensor::from_array(([1usize, 1usize, text_len], vec![1.0f32; text_len]))
                    .map_err(|e| engine_err(format!("text_mask tensor: {e}")))?;
            let lmask = Tensor::from_array(
                ([1usize, 1usize, latent_len], latent_mask.clone()),
            )
            .map_err(|e| engine_err(format!("latent_mask tensor: {e}")))?;
            let total =
                Tensor::from_array(([1usize], vec![total_steps]))
                    .map_err(|e| engine_err(format!("total_step tensor: {e}")))?;
            let current =
                Tensor::from_array(([1usize], vec![step as f32]))
                    .map_err(|e| engine_err(format!("current_step tensor: {e}")))?;

            let ve_outputs: SessionOutputs<'_> = ensemble
                .vector_estimator
                .run(ort::inputs![
                    "noisy_latent" => noisy,
                    "text_emb" => emb,
                    "style_ttl" => sttl,
                    "text_mask" => tmask,
                    "latent_mask" => lmask,
                    "total_step" => total,
                    "current_step" => current
                ])
                .map_err(|e| engine_err(format!("vector estimator: {e}")))?;
            let out_value = ve_outputs
                .get("denoised_latent")
                .ok_or_else(|| engine_err("vector estimator returned no 'denoised_latent'"))?;
            let (_shape, out_data) = out_value
                .try_extract_tensor::<f32>()
                .map_err(|e| engine_err(format!("extract denoised_latent: {e}")))?;
            latent = out_data.to_vec();
        }

        // 4. Vocoder
        let latent_tensor =
            Tensor::from_array(([1usize, latent_dim, latent_len], latent))
                .map_err(|e| engine_err(format!("latent tensor: {e}")))?;
        let voc_outputs: SessionOutputs<'_> = ensemble
            .vocoder
            .run(ort::inputs!["latent" => latent_tensor])
            .map_err(|e| engine_err(format!("vocoder: {e}")))?;
        let wav_value = voc_outputs
            .get("wav_tts")
            .ok_or_else(|| engine_err("vocoder returned no 'wav_tts'"))?;
        let (_shape, wav_data) = wav_value
            .try_extract_tensor::<f32>()
            .map_err(|e| engine_err(format!("extract wav: {e}")))?;
        let mut wav = wav_data.to_vec();
        if wav.len() > wav_len {
            wav.truncate(wav_len);
        }
        Ok(wav)
    }
}

impl TtsEngine for SupertonicEngine {
    fn id(&self) -> &str {
        &self.manifest.id
    }

    fn languages(&self) -> Vec<&'static str> {
        vec!["id", "en"]
    }

    fn voices(&self) -> Vec<VoiceInfo> {
        self.manifest
            .voices
            .iter()
            .map(|v| VoiceInfo {
                id: v.id.clone(),
                name: v.name.clone(),
                language: v.language.clone(),
                gender: v.gender.clone(),
                sample_path: None,
            })
            .collect()
    }

    fn synth(&self, req: SynthRequest) -> EngineResult<SynthResult> {
        let sentences = audio::text_to_sentences(&req.text);
        if sentences.is_empty() {
            return Err(engine_err("nothing to synthesize"));
        }
        let lang = detect_lang(&req.text);
        let mut chunks: Vec<Vec<f32>> = Vec::with_capacity(sentences.len());
        for sentence in &sentences {
            match self.infer_sentence(sentence, lang, &req.voice_id, req.speed, req.effort) {
                Ok(wav) if !wav.is_empty() => chunks.push(wav),
                Ok(_) => {}
                Err(err) => return Err(err),
            }
        }
        if chunks.is_empty() {
            return Err(engine_err("no audio produced"));
        }
        let sample_rate = self.config.sample_rate();
        let samples = audio::join_with_pauses(&chunks, sample_rate, 80);
        audio::write_wav_16(&req.out_path, &samples, sample_rate)?;
        let duration_ms = (samples.len() as u64 * 1000) / sample_rate as u64;
        Ok(SynthResult {
            duration_ms,
            sample_rate,
            out_path: req.out_path,
        })
    }
}

/// Unused placeholder path helper kept for symmetry with other adapters.
#[allow(dead_code)]
pub fn voice_style_path(dir: &Path, voice_id: &str) -> PathBuf {
    dir.join(format!("{voice_id}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::manifest::{EngineFilePaths, EngineOptions, EngineVoice};
    use crate::engine::phonemize::Lang;

    fn test_manifest() -> EngineManifest {
        EngineManifest {
            id: "supertonic-3".into(),
            name: "Supertonic 3".into(),
            family: "supertonic".into(),
            languages: vec!["id".into(), "en".into()],
            voices: vec![EngineVoice {
                id: "F1".into(),
                name: "F1".into(),
                language: "en".into(),
                gender: Some("female".into()),
            }],
            sample_rate: 44100,
            files: EngineFilePaths {
                model: "vector_estimator.onnx".into(),
                config: "tts.json".into(),
            },
            options: EngineOptions { speed: true },
        }
    }

    #[test]
    fn missing_config_is_a_clean_error() {
        let dir = std::env::temp_dir().join("lips-supertonic-missing");
        let err = SupertonicEngine::load(&test_manifest(), &dir).err().expect("must fail");
        assert!(err.0.contains("read"));
    }

    #[test]
    fn parses_tts_config() {
        let json = r#"{
            "ttl": { "latent_dim": 24, "chunk_compress_factor": 6 },
            "ae": { "sample_rate": 44100, "base_chunk_size": 512 }
        }"#;
        let cfg: SupertonicConfig = serde_json::from_str(json).unwrap();
        assert_eq!(cfg.latent_dim(), 144);
        assert_eq!(cfg.chunk_size(), 3072);
        assert_eq!(cfg.sample_rate(), 44100);
    }

    #[test]
    fn parses_voice_style() {
        let json = r#"{
            "style_ttl": { "dims": [1, 2, 2], "data": [[[0.1, 0.2], [0.3, 0.4]]] },
            "style_dp": { "dims": [1, 1, 2], "data": [[[0.5, 0.6]]] }
        }"#;
        let dir = std::env::temp_dir().join("lips-supertonic-style-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("F1.json");
        std::fs::write(&path, json).unwrap();
        let style = VoiceStyle::read(&path).unwrap();
        assert_eq!(style.ttl_shape, [1, 2, 2]);
        assert_eq!(style.ttl, vec![0.1, 0.2, 0.3, 0.4]);
        assert_eq!(style.dp_shape, [1, 1, 2]);
        assert_eq!(style.dp, vec![0.5, 0.6]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn preprocess_wraps_language_and_adds_period() {
        assert_eq!(preprocess_text("Halo dunia", "id"), "<id>Halo dunia.</id>");
        assert_eq!(preprocess_text("Halo.", "id"), "<id>Halo.</id>");
        assert_eq!(preprocess_text("  A\u{2014}B  ", "en"), "<en>A-B.</en>");
        assert_eq!(preprocess_text("   ", "en"), "");
    }

    #[test]
    fn text_to_ids_maps_known_chars() {
        // indexer: char 60 ('<') -> 1, char 97 ('a') -> 5, unknown -> -1
        let mut indexer = vec![-1i32; 128];
        indexer[60] = 1;
        indexer[62] = 2;
        indexer[97] = 5;
        indexer[98] = 6;
        let ids = text_to_ids("<ab>?", &indexer);
        assert_eq!(ids, vec![1, 5, 6, 2]);
    }

    #[test]
    fn detects_indonesian_and_english() {
        assert_eq!(detect_lang("Dia tidak tahu bahwa saya sudah ada di sini dan itu baik."), "id");
        assert_eq!(detect_lang("He did not know that the letter was in the drawer."), "en");
    }

    #[test]
    fn noise_is_deterministic_and_bounded() {
        let a = gaussian_noise(1000, 42);
        let b = gaussian_noise(1000, 42);
        let c = gaussian_noise(1000, 43);
        assert_eq!(a, b);
        assert_ne!(a, c);
        let mean: f32 = a.iter().sum::<f32>() / a.len() as f32;
        assert!(mean.abs() < 0.2, "mean {mean}");
        assert!(a.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn latent_layout_matches_reference() {
        // 1.0 s at 44.1 kHz, chunk 3072 -> ceil(44100/3072) = 15
        let (wav_len, latent_len, mask) = latent_layout(1.0, 44100, 3072);
        assert_eq!(wav_len, 44100);
        assert_eq!(latent_len, 15);
        assert_eq!(mask.len(), 15);
        assert!(mask.iter().all(|v| *v == 1.0));
    }

    #[test]
    fn effort_maps_to_more_steps() {
        assert!(steps_for(Effort::Low) < steps_for(Effort::Medium));
        assert!(steps_for(Effort::Medium) < steps_for(Effort::High));
        assert_eq!(steps_for(Effort::Medium), 6);
    }

    #[test]
    fn lang_enum_still_available_for_piper() {
        assert_eq!(Lang::Indonesian.espeak_voice(), "id");
        assert_eq!(Lang::English.espeak_voice(), "en-us");
    }
}
