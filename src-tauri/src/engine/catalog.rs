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
    /// Path of the `.onnx` inside the repo.
    pub model_path: &'static str,
    /// Path of the `.onnx.json` inside the repo.
    pub config_path: &'static str,
    /// Approximate download size in bytes (sum of both files, from HEAD).
    pub approx_size: u64,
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

    pub fn file_name(path: &str) -> &str {
        path.rsplit('/').next().unwrap_or(path)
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
        // 63_221_984 + 6_141
        approx_size: 63_228_125,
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
        // 63_201_294 + 4_885
        approx_size: 63_206_179,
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
        // 63_516_051 + 5_774
        approx_size: 63_521_825,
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
        // 63_516_051 + 5_774
        approx_size: 63_521_825,
        description: "Bilingual Indonesian-English male voice, Apache-2.0, fast on CPU.",
    },
];

pub fn find(engine_id: &str) -> Option<&'static CatalogEngine> {
    CATALOG.iter().find(|e| e.id == engine_id)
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
}
