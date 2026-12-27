//! Hard-coded catalog of downloadable engines (Hugging Face sources).

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogVoice {
    pub id: &'static str,
    pub name: &'static str,
    pub language: &'static str,
    pub gender: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEngine {
    pub id: &'static str,
    pub name: &'static str,
    pub family: &'static str,
    pub languages: &'static [&'static str],
    pub voices: &'static [CatalogVoice],
    pub sample_rate: u32,
    /// Hugging Face repo, e.g. `rhasspy/piper-voices`.
    pub repo: &'static str,
    /// Path of the main model file inside the repo.
    pub model_path: &'static str,
    /// Path of the model config file inside the repo.
    pub config_path: &'static str,
    /// Extra files (relative paths inside the repo) needed by multi-file engines.
    /// Downloaded flat into the engine folder; the file name is the last path
    /// component.
    pub extra_files: &'static [&'static str],
    /// Approximate download size in bytes (sum of all files, from the HF API).
    pub approx_size: u64,
    /// Shown first and installed by default in setup: the safe pick for a new user.
    pub recommended: bool,
    pub description: &'static str,
}

impl CatalogEngine {
    pub fn model_url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/main/{}",
            self.repo, self.model_path
        )
    }

    pub fn config_url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/main/{}",
            self.repo, self.config_path
        )
    }

    pub fn extra_url(&self, path: &str) -> String {
        format!("https://huggingface.co/{}/resolve/main/{}", self.repo, path)
    }

    pub fn file_name(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
    }

    /// Every file to download: (repo path, flat file name, label for progress).
    pub fn download_plan(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let mut plan = vec![
            (self.model_path, Self::file_name(self.model_path), "model"),
            (self.config_path, Self::file_name(self.config_path), "config"),
        ];
        for extra in self.extra_files {
            plan.push((extra, Self::file_name(extra), Self::file_name(extra)));
        }
        plan
    }
}

const PIPER_ID_VOICES: &[CatalogVoice] = &[CatalogVoice {
    id: "speaker_0",
    name: "Default",
    language: "id",
    gender: None,
}];

const PIPER_EN_VOICES: &[CatalogVoice] = &[CatalogVoice {
    id: "speaker_0",
    name: "Default",
    language: "en",
    gender: Some("female"),
}];

const ARBO_NINA_VOICES: &[CatalogVoice] = &[CatalogVoice {
    id: "speaker_0",
    name: "Nina",
    language: "id",
    gender: Some("female"),
}];

const ARBO_OMAR_VOICES: &[CatalogVoice] = &[CatalogVoice {
    id: "speaker_0",
    name: "Omar",
    language: "id",
    gender: Some("male"),
}];

/// Supertonic 3 has 10 preset voices (F1-F5, M1-M5). Every voice reads every
/// language the model supports (31 languages incl. Indonesian and English);
/// the voice only changes the timbre, not the language coverage.
const SUPERTONIC_VOICES: &[CatalogVoice] = &[
    CatalogVoice { id: "F1", name: "F1 · female", language: "multi", gender: Some("female") },
    CatalogVoice { id: "F2", name: "F2 · female", language: "multi", gender: Some("female") },
    CatalogVoice { id: "F3", name: "F3 · female", language: "multi", gender: Some("female") },
    CatalogVoice { id: "F4", name: "F4 · female", language: "multi", gender: Some("female") },
    CatalogVoice { id: "F5", name: "F5 · female", language: "multi", gender: Some("female") },
    CatalogVoice { id: "M1", name: "M1 · male", language: "multi", gender: Some("male") },
    CatalogVoice { id: "M2", name: "M2 · male", language: "multi", gender: Some("male") },
    CatalogVoice { id: "M3", name: "M3 · male", language: "multi", gender: Some("male") },
    CatalogVoice { id: "M4", name: "M4 · male", language: "multi", gender: Some("male") },
    CatalogVoice { id: "M5", name: "M5 · male", language: "multi", gender: Some("male") },
];

/// Supertonic 3 model files (Supertone/supertonic-3, onnx/).
const SUPERTONIC_CONFIG_FILE: &str = "onnx/tts.json";
const SUPERTONIC_MODEL_FILE: &str = "onnx/vector_estimator.onnx";
const SUPERTONIC_EXTRA_FILES: &[&str] = &[
    "onnx/duration_predictor.onnx",
    "onnx/text_encoder.onnx",
    "onnx/vocoder.onnx",
    "onnx/unicode_indexer.json",
    "voice_styles/F1.json",
    "voice_styles/F2.json",
    "voice_styles/F3.json",
    "voice_styles/F4.json",
    "voice_styles/F5.json",
    "voice_styles/M1.json",
    "voice_styles/M2.json",
    "voice_styles/M3.json",
    "voice_styles/M4.json",
    "voice_styles/M5.json",
];

pub const CATALOG: &[CatalogEngine] = &[
    CatalogEngine {
        id: "piper-id_ID-news_tts-medium",
        name: "Piper Indonesian (news_tts)",
        family: "piper",
        languages: &["id"],
        voices: PIPER_ID_VOICES,
        sample_rate: 22050,
        repo: "rhasspy/piper-voices",
        model_path: "id/id_ID/news_tts/medium/id_ID-news_tts-medium.onnx",
        config_path: "id/id_ID/news_tts/medium/id_ID-news_tts-medium.onnx.json",
        extra_files: &[],
        // 63_221_984 + 6_141
        approx_size: 63_228_125,
        recommended: false,
        description: "Indonesian news-reader voice, medium quality, 22 kHz.",
    },
    CatalogEngine {
        id: "piper-en_US-lessac-medium",
        name: "Piper English (lessac)",
        family: "piper",
        languages: &["en"],
        voices: PIPER_EN_VOICES,
        sample_rate: 22050,
        repo: "rhasspy/piper-voices",
        model_path: "en/en_US/lessac/medium/en_US-lessac-medium.onnx",
        config_path: "en/en_US/lessac/medium/en_US-lessac-medium.onnx.json",
        extra_files: &[],
        // 63_201_294 + 4_885
        approx_size: 63_206_179,
        recommended: false,
        description: "English US voice, medium quality, 22 kHz.",
    },
    CatalogEngine {
        id: "arbotts-nina-v3",
        name: "ArboTTS Nina v3 (Indonesian)",
        family: "piper",
        languages: &["id"],
        voices: ARBO_NINA_VOICES,
        sample_rate: 22050,
        repo: "arbo-team/arbotts-nina-v3",
        model_path: "arbotts_v3_nina_fp32.onnx",
        config_path: "arbotts_v3_nina_fp32.onnx.json",
        extra_files: &[],
        // 63_516_051 + 5_774
        approx_size: 63_521_825,
        recommended: false,
        description: "Bilingual Indonesian-English voice with native code-switching, Apache-2.0.",
    },
    CatalogEngine {
        id: "arbotts-omar-v3",
        name: "ArboTTS Omar v3 (Indonesian)",
        family: "piper",
        languages: &["id"],
        voices: ARBO_OMAR_VOICES,
        sample_rate: 22050,
        repo: "arbo-team/arbotts-omar-v3",
        model_path: "arbotts_v3_omar_fp32.onnx",
        config_path: "arbotts_v3_omar_fp32.onnx.json",
        extra_files: &[],
        // 63_516_051 + 5_774
        approx_size: 63_521_825,
        recommended: false,
        description: "Bilingual Indonesian-English male voice, Apache-2.0, fast on CPU.",
    },
    CatalogEngine {
        id: "supertonic-3",
        name: "Supertonic 3 (multilingual)",
        family: "supertonic",
        languages: &["id", "en"],
        voices: SUPERTONIC_VOICES,
        sample_rate: 44100,
        repo: "Supertone/supertonic-3",
        model_path: SUPERTONIC_MODEL_FILE,
        config_path: SUPERTONIC_CONFIG_FILE,
        extra_files: SUPERTONIC_EXTRA_FILES,
        // 3_700_147 + 36_416_150 + 256_534_781 + 101_424_195 + 8_253 + 277_676 + 10 * ~291_000
        approx_size: 401_472_000,
        recommended: true,
        description: "31 languages incl. Indonesian and English, 10 voices, OpenRAIL-M, 44.1 kHz.",
    },
];

pub fn find(engine_id: &str) -> Option<&'static CatalogEngine> {
    CATALOG.iter().find(|e| e.id == engine_id)
}

/// The recommended engine (the first one flagged `recommended`).
pub fn recommended() -> Option<&'static CatalogEngine> {
    CATALOG.iter().find(|e| e.recommended)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_are_unique() {
        let mut ids: Vec<&str> = CATALOG.iter().map(|e| e.id).collect();
        ids.sort_unstable();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn urls_point_at_huggingface_resolve() {
        let engine = find("piper-id_ID-news_tts-medium").unwrap();
        assert_eq!(
            engine.model_url(),
            "https://huggingface.co/rhasspy/piper-voices/resolve/main/id/id_ID/news_tts/medium/id_ID-news_tts-medium.onnx"
        );
        assert!(engine.config_url().ends_with(".onnx.json"));
        assert_eq!(CatalogEngine::file_name(engine.model_path), "id_ID-news_tts-medium.onnx");
    }

    #[test]
    fn covers_indonesian_and_english() {
        assert!(CATALOG.iter().any(|e| e.languages.contains(&"id")));
        assert!(CATALOG.iter().any(|e| e.languages.contains(&"en")));
    }

    #[test]
    fn supertonic_is_the_single_recommended_default() {
        let picked: Vec<&CatalogEngine> = CATALOG.iter().filter(|e| e.recommended).collect();
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].id, "supertonic-3");
        // It must cover every language the catalog offers.
        let all_langs: std::collections::BTreeSet<&str> =
            CATALOG.iter().flat_map(|e| e.languages.iter().copied()).collect();
        for lang in all_langs {
            assert!(picked[0].languages.contains(&lang), "missing {lang}");
        }
        assert_eq!(recommended().unwrap().id, "supertonic-3");
    }

    #[test]
    fn supertonic_download_plan_has_all_files() {
        let engine = find("supertonic-3").unwrap();
        let plan = engine.download_plan();
        // vector_estimator + tts.json + 4 extra model files + 10 voice styles
        assert_eq!(plan.len(), 16);
        let names: Vec<&str> = plan.iter().map(|(_, name, _)| *name).collect();
        for expected in [
            "vector_estimator.onnx",
            "tts.json",
            "duration_predictor.onnx",
            "text_encoder.onnx",
            "vocoder.onnx",
            "unicode_indexer.json",
            "F1.json",
            "M5.json",
        ] {
            assert!(names.contains(&expected), "missing {expected}");
        }
        assert!(engine.extra_url("onnx/vocoder.onnx").ends_with("/Supertone/supertonic-3/resolve/main/onnx/vocoder.onnx"));
    }
}
