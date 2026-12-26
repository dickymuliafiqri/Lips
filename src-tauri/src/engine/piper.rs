//! Piper adapter: VITS ONNX model + `.onnx.json` config, phoneme ids in,
//! float32 audio out, written as 16-bit PCM WAV.

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use ort::{
    environment::Environment,
    ep,
    session::{Session, SessionOutputs},
    value::Tensor,
};

use super::{
    audio,
    engine_err,
    manifest::{EngineManifest, PiperConfig},
    phonemize::{self, Lang},
    Effort, EngineResult, SynthRequest, SynthResult, TtsEngine, VoiceInfo,
};

/// Piper preprocessor conventions: the phoneme sequence is wrapped in
/// BOS/EOS and a padding id is inserted after every symbol.
const PAD: &str = "_";
const BOS: &str = "^";
const EOS: &str = "$";

fn environment() -> EngineResult<Environment> {
    static ENV: OnceLock<Option<Environment>> = OnceLock::new();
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

/// Piper's `phonemes_to_ids` (piper1-gpl v1.5.0):
/// `[BOS, PAD] + for each known phoneme: [phoneme, PAD] + [EOS]`.
/// Unknown phonemes are skipped. Returns `None` when nothing is speakable.
pub fn phonemes_to_ids(config: &PiperConfig, phonemes: &str) -> Option<Vec<i64>> {
    let map = &config.phoneme_id_map;
    let (Some(bos), Some(eos), Some(pad)) = (map.get(BOS), map.get(EOS), map.get(PAD)) else {
        return None;
    };

    let mut ids: Vec<i64> = Vec::with_capacity(phonemes.len() * 2 + 4);
    ids.extend(bos);
    ids.extend(pad);
    let mut speakable = false;
    for ch in phonemes.chars() {
        let key = ch.to_string();
        // The id map is the source of truth: symbols the voice doesn't know
        // are skipped instead of feeding unknown ids to the model.
        if let Some(ch_ids) = map.get(&key) {
            ids.extend(ch_ids);
            ids.extend(pad);
            if !ch.is_whitespace() {
                speakable = true;
            }
        }
    }
    if !speakable {
        return None;
    }
    ids.extend(eos);
    Some(ids)
}

pub struct PiperEngine {
    manifest: EngineManifest,
    config: PiperConfig,
    session: Mutex<Session>,
    lang: Lang,
}

impl PiperEngine {
    /// `EngineFactory` entry point used by `EngineRegistry`.
    pub fn create(manifest: &EngineManifest, dir: &Path) -> EngineResult<Box<dyn TtsEngine>> {
        Self::load(manifest, dir).map(|e| Box::new(e) as Box<dyn TtsEngine>)
    }

    pub fn load(manifest: &EngineManifest, dir: &Path) -> EngineResult<Self> {
        let config_path = manifest.config_path(dir);
        let model_path = manifest.model_path(dir);
        if !model_path.exists() {
            return Err(engine_err(format!(
                "model file missing: {}",
                model_path.display()
            )));
        }
        if !config_path.exists() {
            return Err(engine_err(format!(
                "config file missing: {}",
                config_path.display()
            )));
        }

        let config = PiperConfig::read(&config_path).map_err(engine_err)?;
        if config.phoneme_id_map.is_empty() {
            return Err(engine_err("config has no phoneme_id_map"));
        }

        let env = environment()?;
        let mut builder = Session::builder(&env)
            .map_err(|e| engine_err(format!("session builder: {e}")))?
            .with_execution_providers([ep::CPU::default().build()])
            .map_err(|e| engine_err(format!("session builder: {e}")))?;
        let session = builder
            .commit_from_file(&model_path)
            .map_err(|e| engine_err(format!("load piper model: {e}")))?;

        let lang = Lang::from_family(config.language_family());
        Ok(Self {
            manifest: manifest.clone(),
            config,
            session: Mutex::new(session),
            lang,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.config.sample_rate()
    }

    fn speaker_id_for(&self, voice_id: &str) -> i64 {
        if let Some(id) = self.config.speaker_id_map.get(voice_id) {
            return *id;
        }
        voice_id
            .rsplit(['_', '/'])
            .next()
            .and_then(|n| n.parse::<i64>().ok())
            .unwrap_or(0)
    }

    /// Phoneme string -> interleaved phoneme ids the VITS model expects.
    fn phoneme_ids(&self, phonemes: &str) -> Option<Vec<i64>> {
        phonemes_to_ids(&self.config, phonemes)
    }

    fn run_model(&self, ids: &[i64], speaker_id: i64, speed: f32, effort: Effort) -> EngineResult<Vec<f32>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let len = ids.len() as i64;
        let input = Tensor::from_array(([1usize, ids.len()], ids.to_vec()))
            .map_err(|e| engine_err(format!("input tensor: {e}")))?;
        let lengths =
            Tensor::from_array(([1usize], vec![len])).map_err(|e| engine_err(format!("lengths tensor: {e}")))?;
        let speed = if speed.is_finite() && speed > 0.1 { speed } else { 1.0 };
        let noise = effort.noise_scale();
        // length_scale is inversely related to speed: 2x speed = half the frames.
        // Effort scales the model's own sampling noise: low = steadier,
        // high = more expressive.
        let scales = Tensor::from_array((
            [3usize],
            vec![
                self.config.inference.noise_scale * noise,
                self.config.inference.length_scale / speed,
                self.config.inference.noise_w * noise,
            ],
        ))
        .map_err(|e| engine_err(format!("scales tensor: {e}")))?;

        let mut session = self
            .session
            .lock()
            .map_err(|_| engine_err("piper session poisoned"))?;

        let outputs: SessionOutputs<'_> = if self.config.num_speakers > 1 {
            let sid = Tensor::from_array(([1usize], vec![speaker_id]))
                .map_err(|e| engine_err(format!("sid tensor: {e}")))?;
            session
                .run(ort::inputs![
                    "input" => input,
                    "input_lengths" => lengths,
                    "scales" => scales,
                    "sid" => sid
                ])
                .map_err(|e| engine_err(format!("piper inference: {e}")))?
        } else {
            session
                .run(ort::inputs![
                    "input" => input,
                    "input_lengths" => lengths,
                    "scales" => scales
                ])
                .map_err(|e| engine_err(format!("piper inference: {e}")))?
        };

        let fallback = outputs.values().next();
        let audio_value = match outputs.get("output") {
            Some(value) => value,
            None => fallback
                .as_deref()
                .ok_or_else(|| engine_err("model returned no outputs"))?,
        };
        let (_shape, data) = audio_value
            .try_extract_tensor::<f32>()
            .map_err(|e| engine_err(format!("extract audio: {e}")))?;
        Ok(data.to_vec())
    }
}

impl TtsEngine for PiperEngine {
    fn id(&self) -> &str {
        &self.manifest.id
    }

    fn languages(&self) -> Vec<&'static str> {
        // Only two language front-ends ship in this build.
        vec![match self.lang {
            Lang::Indonesian => "id",
            Lang::English => "en",
        }]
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
        let speaker = self.speaker_id_for(&req.voice_id);
        let sentences = audio::text_to_sentences(&req.text);
        if sentences.is_empty() {
            return Err(engine_err("nothing to synthesize"));
        }

        let mut chunks: Vec<Vec<f32>> = Vec::with_capacity(sentences.len());
        for sentence in &sentences {
            let phonemes = phonemize::phonemize(sentence, self.lang);
            let Some(ids) = self.phoneme_ids(&phonemes) else {
                continue; // nothing speakable in this sentence
            };
            chunks.push(self.run_model(&ids, speaker, req.speed, req.effort)?);
        }
        if chunks.is_empty() {
            return Err(engine_err("no speakable phonemes after filtering"));
        }

        let sample_rate = self.sample_rate();
        let samples = audio::join_with_pauses(&chunks, sample_rate, 60);
        audio::write_wav_16(&req.out_path, &samples, sample_rate)?;

        let duration_ms = (samples.len() as u64 * 1000) / sample_rate as u64;
        Ok(SynthResult {
            duration_ms,
            sample_rate,
            out_path: req.out_path,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::manifest::{EngineFilePaths, EngineOptions, EngineVoice};

    fn demo_manifest() -> EngineManifest {
        EngineManifest {
            id: "piper-demo".into(),
            name: "Piper Demo".into(),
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
                model: "demo.onnx".into(),
                config: "demo.onnx.json".into(),
            },
            options: EngineOptions { speed: true },
        }
    }

    #[test]
    fn missing_model_file_is_a_clean_error() {
        let dir = std::env::temp_dir().join("lips-piper-missing-model");
        let err = PiperEngine::load(&demo_manifest(), &dir).err().expect("must fail");
        assert!(err.0.contains("model file missing"));
    }

    fn config_with_id_map() -> PiperConfig {
        let json = r#"{
            "audio": { "sample_rate": 22050 },
            "espeak": { "voice": "id" },
            "inference": { "noise_scale": 0.5, "length_scale": 1.0, "noise_w": 0.333 },
            "phoneme_id_map": {
                "_": [0], "^": [1], "$": [2], " ": [3], "a": [14], "m": [25], "k": [23], "n": [26]
            }
        }"#;
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn phoneme_ids_match_piper_layout() {
        let config = config_with_id_map();
        let ids = phonemes_to_ids(&config, "makan").expect("speakable");
        // BOS, PAD, then (phoneme, PAD)*, then EOS.
        assert_eq!(ids, vec![1, 0, 25, 0, 14, 0, 23, 0, 14, 0, 26, 0, 2]);
    }

    #[test]
    fn phoneme_ids_skip_unknown_symbols() {
        let config = config_with_id_map();
        // 'q' is not in this voice's id map.
        let ids = phonemes_to_ids(&config, "aqa").expect("speakable");
        assert_eq!(ids, vec![1, 0, 14, 0, 14, 0, 2]);
    }

    #[test]
    fn phoneme_ids_reject_empty_speech() {
        let config = config_with_id_map();
        assert!(phonemes_to_ids(&config, "").is_none());
        assert!(phonemes_to_ids(&config, "   ").is_none());
        assert!(phonemes_to_ids(&config, "qqq").is_none());
    }
}
