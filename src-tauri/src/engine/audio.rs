//! Text preprocessing and 16-bit PCM WAV output.

use super::{engine_err, speech_text, EngineResult};
use hound::{SampleFormat, WavSpec, WavWriter};
use std::path::Path;

/// Sentences longer than this are cut at a word boundary before synthesis so
/// a single phoneme sequence never blows past the model's comfortable length.
const MAX_SENTENCE_CHARS: usize = 280;

/// Normalizes text into speakable sentences: expands common abbreviations,
/// drops markup/URLs, keeps digits (Piper maps them to number phonemes), and
/// enforces terminal punctuation so every chunk ends a prosodic phrase.
pub fn normalize_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => text.push(ch),
        }
    }

    let text = text
        .replace('\u{2018}', "'")
        .replace('\u{2019}', "'")
        .replace('\u{201c}', "\"")
        .replace('\u{201d}', "\"")
        .replace('\u{2014}', " - ")
        .replace('\u{2013}', "-")
        .replace('\u{2026}', "...")
        .replace('\u{00a0}', " ");

    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        let lower = word.to_ascii_lowercase();
        let replacement: Option<&str> = match lower.as_str() {
            "mr." | "mrs." | "ms." | "dr." | "prof." | "st." | "jr." | "sr." | "vs." | "etc." => None,
            "e.g." => Some("for example"),
            "i.e." => Some("that is"),
            "&" => Some("dan"),
            _ => None,
        };
        match replacement {
            Some(r) => out.push_str(r),
            None => out.push_str(word),
        }
        word.clear();
    };

    for ch in text.chars() {
        if ch.is_alphanumeric() || matches!(ch, '\'' | '.' | '-' | '_' | '/' | ':' | '@' | '&') {
            word.push(ch);
        } else {
            // URLs and e-mails are not speakable; drop the token entirely.
            let looks_like_url = word.starts_with("http") || word.contains('@') || word.contains("www.");
            if looks_like_url {
                word.clear();
            } else {
                flush(&mut word, &mut out);
            }
            out.push(ch);
            out.push(' ');
        }
    }
    flush(&mut word, &mut out);

    let mut cleaned = String::with_capacity(out.len());
    let mut last_space = false;
    for ch in out.chars() {
        if ch.is_whitespace() {
            if !last_space {
                cleaned.push(' ');
            }
            last_space = true;
        } else {
            cleaned.push(ch);
            last_space = false;
        }
    }
    cleaned.trim().to_string()
}

/// Abbreviations that must not end a sentence when followed by a capital word.
const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "st", "jr", "sr", "vs", "etc", "no", "vol", "ch",
    "e.g", "i.e", "a.m", "p.m", "u.s", "dll", "dsb", "dkk", "yth",
];

fn ends_with_abbreviation(text: &str) -> bool {
    let trimmed = text.trim_end();
    let Some(body) = trimmed.strip_suffix('.') else {
        return false;
    };
    let word: String = body
        .chars()
        .rev()
        .take_while(|c| c.is_alphabetic() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let lower = word.to_lowercase();
    if ABBREVIATIONS.contains(&lower.as_str()) {
        return true;
    }
    // Single-letter initials ("A.") or short dotted initials ("J.K.").
    let letters: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
    lower.starts_with(|c: char| c.is_alphabetic())
        && !lower.contains('.')
        && letters.len() == 1
        && word.chars().all(|c| c.is_uppercase())
}

/// Splits normalized text into sentence chunks, each ending with punctuation.
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        current.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            // Decimal numbers ("3.14") and abbreviations ("Mr.", "e.g.") do
            // not end a sentence.
            let inside_number = ch == '.'
                && i > 0
                && chars[i - 1].is_ascii_digit()
                && chars.get(i + 1).map(|c| c.is_ascii_digit()).unwrap_or(false);
            let after_abbreviation = ch == '.' && ends_with_abbreviation(&current);
            if inside_number || after_abbreviation {
                i += 1;
                continue;
            }
            // Absorb closing quotes/brackets and trailing spaces.
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j], '"' | '\'' | ')' | ']' | '}' | ' ') {
                if chars[j] != ' ' {
                    current.push(chars[j]);
                }
                j += 1;
            }
            let trimmed = current.trim();
            if trimmed.chars().any(|c| c.is_alphanumeric()) {
                sentences.push(ensure_terminal(trimmed));
            }
            current.clear();
            i = j;
            continue;
        }
        i += 1;
    }
    let rest = current.trim();
    if rest.chars().any(|c| c.is_alphanumeric()) {
        sentences.push(ensure_terminal(rest));
    }

    let mut out = Vec::new();
    for sentence in sentences {
        if sentence.chars().count() <= MAX_SENTENCE_CHARS {
            out.push(sentence);
        } else {
            out.extend(hard_wrap(&sentence, MAX_SENTENCE_CHARS));
        }
    }
    out
}

fn ensure_terminal(sentence: &str) -> String {
    if matches!(sentence.chars().last(), Some('.' | '!' | '?' | ':' | ';')) {
        sentence.to_string()
    } else {
        format!("{sentence}.")
    }
}

fn hard_wrap(text: &str, max: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text.trim().to_string();
    while rest.chars().count() > max {
        let chars: Vec<char> = rest.chars().collect();
        let mut cut = max;
        if let Some(pos) = chars[..max].iter().rposition(|c| *c == ' ') {
            if pos > max / 3 {
                cut = pos;
            }
        }
        let piece: String = chars[..cut].iter().collect();
        let piece = piece.trim().to_string();
        if !piece.is_empty() {
            parts.push(piece);
        }
        rest = chars[cut..].iter().collect::<String>().trim().to_string();
    }
    if !rest.is_empty() {
        parts.push(rest);
    }
    parts
}

/// Full preprocessing pipeline for one segment: speech normalization (ellipsis,
/// repeated punctuation, symbols) then sentence splitting.
pub fn text_to_sentences(raw: &str) -> Vec<String> {
    let lang = speech_text::SpeechLang::detect(raw);
    let speech = speech_text::normalize_for_speech(raw, lang);
    let normalized = normalize_text(&speech);
    split_sentences(&normalized)
}

/// Writes mono 16-bit PCM WAV. Returns frames written.
pub fn write_wav_16(
    path: &Path,
    samples: &[f32],
    sample_rate: u32,
) -> EngineResult<u64> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            engine_err(format!("create audio dir {}: {e}", parent.display()))
        })?;
    }
    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer =
        WavWriter::create(path, spec).map_err(|e| engine_err(format!("wav create: {e}")))?;
    for &sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let quantized = (clamped * i16::MAX as f32).round() as i16;
        writer
            .write_sample(quantized)
            .map_err(|e| engine_err(format!("wav write: {e}")))?;
    }
    writer
        .finalize()
        .map_err(|e| engine_err(format!("wav finalize: {e}")))?;
    Ok(samples.len() as u64)
}

/// Concatenates sentence audio with short pauses between sentences.
pub fn join_with_pauses(chunks: &[Vec<f32>], sample_rate: u32, pause_ms: u32) -> Vec<f32> {
    let pause = (sample_rate as u64 * pause_ms as u64 / 1000) as usize;
    let total: usize = chunks.iter().map(|c| c.len()).sum::<usize>() + pause * chunks.len().saturating_sub(1);
    let mut out = Vec::with_capacity(total);
    for (i, chunk) in chunks.iter().enumerate() {
        if i > 0 {
            out.extend(std::iter::repeat(0.0).take(pause));
        }
        out.extend_from_slice(chunk);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_whitespace_and_quotes() {
        let out = normalize_text("Halo\u{2026}  dunia \u{2014} apakabar?");
        assert_eq!(out, "Halo... dunia - apakabar?");
    }
    #[test]
    fn drops_markup_and_urls() {
        let out = normalize_text("<b>Lihat</b> https://example.com/x sekarang");
        assert!(!out.contains("http"));
        assert!(!out.contains('<'));
        assert!(out.contains("Lihat"));
        assert!(out.contains("sekarang"));
    }

    #[test]
    fn expands_abbreviations() {
        let out = normalize_text("Misalnya e.g. ini & itu");
        assert!(out.contains("for example"));
    }

    #[test]
    fn splits_sentences_with_terminal_punctuation() {
        let sentences = split_sentences("Satu. Dua! Tiga");
        assert_eq!(sentences, vec!["Satu.", "Dua!", "Tiga."]);
    }

    #[test]
    fn ellipsis_does_not_create_empty_sentences() {
        let sentences = text_to_sentences("Aku tidak tahu... benar-benar tidak.");
        assert_eq!(sentences, vec!["Aku tidak tahu, benar-benar tidak."]);
        assert!(sentences.iter().all(|s| s.chars().any(|c| c.is_alphanumeric())));
    }

    #[test]
    fn ellipsis_at_the_end_is_one_sentence() {
        let sentences = text_to_sentences("Halo...");
        assert_eq!(sentences, vec!["Halo."]);
        let sentences = text_to_sentences("Hmm....");
        assert_eq!(sentences, vec!["Hmm."]);
    }

    #[test]
    fn repeated_bang_and_question_collapse() {
        let sentences = text_to_sentences("Wow!!! Serius!? Ya??");
        assert_eq!(sentences, vec!["Wow!", "Serius?", "Ya?"]);
    }

    #[test]
    fn does_not_split_decimals_or_abbreviations() {
        let sentences = split_sentences("Nilainya 3.14 kali lipat. Selesai.");
        assert_eq!(sentences, vec!["Nilainya 3.14 kali lipat.", "Selesai."]);
        let sentences = split_sentences("Mr. Smith pergi ke pasar.");
        assert_eq!(sentences, vec!["Mr. Smith pergi ke pasar."]);
    }

    #[test]
    fn symbols_are_normalized_before_splitting() {
        let sentences = text_to_sentences("Diskon 50% & bonus ★ hari ini.");
        assert_eq!(sentences, vec!["Diskon 50 persen dan bonus hari ini."]);
    }

    #[test]
    fn wraps_overlong_sentences() {
        let long = "kata ".repeat(100);
        let sentences = split_sentences(&long);
        assert!(sentences.len() > 1);
        for s in &sentences {
            assert!(s.chars().count() <= MAX_SENTENCE_CHARS);
        }
    }

    #[test]
    fn wav_writer_round_trips() {
        let dir = std::env::temp_dir().join("lips-engine-wav-test");
        let path = dir.join("tone.wav");
        let samples: Vec<f32> = (0..100).map(|i| (i as f32 / 100.0) * 0.5).collect();
        let frames = write_wav_16(&path, &samples, 16000).unwrap();
        assert_eq!(frames, 100);

        let reader = hound::WavReader::open(&path).unwrap();
        let spec = reader.spec();
        assert_eq!(spec.channels, 1);
        assert_eq!(spec.sample_rate, 16000);
        assert_eq!(spec.bits_per_sample, 16);
        assert_eq!(reader.len(), 100);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn clamps_out_of_range_samples() {
        let dir = std::env::temp_dir().join("lips-engine-wav-clamp");
        let path = dir.join("loud.wav");
        write_wav_16(&path, &[2.0, -2.0], 8000).unwrap();
        let mut reader = hound::WavReader::open(&path).unwrap();
        let values: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap()).collect();
        assert_eq!(values, vec![i16::MAX, -i16::MAX]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn joins_chunks_with_pauses() {
        let chunks = vec![vec![1.0; 10], vec![1.0; 10]];
        let joined = join_with_pauses(&chunks, 1000, 5);
        assert_eq!(joined.len(), 25);
        assert_eq!(joined[10], 0.0);
    }
}
