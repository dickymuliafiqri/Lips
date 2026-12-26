//! Word-level timing for karaoke highlighting.
//!
//! Turns the timed word units of an aligner into the `words_json` shape
//! stored on a segment: `[{ startMs, endMs, text }]`, sorted and
//! non-overlapping, covering the segment's own non-space tokens in order.

use serde::{Deserialize, Serialize};

/// One timed word of a segment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WordTiming {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// A raw word unit from an aligner, in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct TimedWord {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Original tokens of a text: the non-space pieces, exactly as written.
pub fn tokens(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

fn clean(word: &str) -> String {
    word.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn matches(unit: &TimedWord, token: &str) -> bool {
    let a = clean(&unit.text);
    let b = clean(token);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a == b
}

/// Matches the aligner's timed words back onto the original tokens, in order.
///
/// Units that cover several original tokens are split by character count.
/// Tokens without a matching unit inherit the gap between their neighbours.
pub fn match_words(original: &[&str], timed: &[TimedWord], fallback_end_ms: u64) -> Vec<WordTiming> {
    if original.is_empty() {
        return Vec::new();
    }
    if timed.is_empty() {
        return even_split(original, fallback_end_ms);
    }

    // Group timed units that correspond to the same original token (e.g. a
    // hyphenated word aligned as two units) and merge them.
    let mut merged: Vec<TimedWord> = Vec::new();
    for unit in timed {
        if let Some(last) = merged.last_mut() {
            if matches(unit, &last.text) && unit.start <= last.end + 0.05 {
                last.end = last.end.max(unit.end);
                continue;
            }
        }
        merged.push(unit.clone());
    }

    // Match greedily in order: for each original token, find the next unit
    // that matches it. Units without a token pair are split across the gap.
    let mut out: Vec<Option<WordTiming>> = vec![None; original.len()];
    let mut cursor = 0usize;
    let mut last_unit_for_index: Vec<usize> = Vec::new();
    for (i, token) in original.iter().enumerate() {
        let mut found: Option<usize> = None;
        for j in cursor..merged.len() {
            if matches(&merged[j], token) {
                found = Some(j);
                break;
            }
        }
        if let Some(j) = found {
            out[i] = Some(WordTiming {
                start_ms: secs_to_ms(merged[j].start),
                end_ms: secs_to_ms(merged[j].end),
                text: (*token).to_string(),
            });
            last_unit_for_index.push(i);
            cursor = j + 1;
        }
    }
    let _ = last_unit_for_index;

    // Some tokens had no direct match (numbers, OOV words): fill from the
    // surrounding timings, or spread the unmatched units over them.
    fill_gaps(original, &mut out, &merged);

    let final_words: Vec<WordTiming> = out
        .into_iter()
        .map(|w| w.expect("filled by fill_gaps"))
        .collect();
    normalize(final_words, fallback_end_ms)
}

fn fill_gaps(original: &[&str], out: &mut [Option<WordTiming>], merged: &[TimedWord]) {
    let n = original.len();
    if n == 0 {
        return;
    }
    // Collect indices without timing.
    let missing: Vec<usize> = (0..n).filter(|i| out[*i].is_none()).collect();
    if missing.is_empty() {
        return;
    }
    // Interpolate between the nearest known neighbours.
    for &i in &missing {
        let prev = (0..i).rev().find_map(|j| out[j].as_ref().map(|w| w.end_ms));
        let next = ((i + 1)..n).find_map(|j| out[j].as_ref().map(|w| w.start_ms));
        let (start, end) = match (prev, next) {
            (Some(p), Some(nx)) if nx > p => {
                // Spread the gap evenly among the missing run
                let run: Vec<usize> = missing.iter().copied().filter(|k| *k >= i).collect();
                let count = run.len().max(1) as u64;
                let step = (nx - p) / count;
                let pos = run.iter().position(|k| *k == i).unwrap_or(0) as u64;
                (p + step * pos, p + step * (pos + 1))
            }
            (Some(p), _) => (p, p + 200),
            (_, Some(nx)) => (nx.saturating_sub(200), nx),
            (None, None) => {
                let unit = merged.get(i).cloned();
                match unit {
                    Some(u) => (secs_to_ms(u.start), secs_to_ms(u.end)),
                    None => (0, 200),
                }
            }
        };
        out[i] = Some(WordTiming {
            start_ms: start,
            end_ms: end.max(start + 1),
            text: original[i].to_string(),
        });
    }
}

fn secs_to_ms(secs: f64) -> u64 {
    (secs.max(0.0) * 1000.0).round() as u64
}

/// Distributes the audio across tokens by character count when the aligner
/// gave nothing.
fn even_split(original: &[&str], end_ms: u64) -> Vec<WordTiming> {
    let total_chars: usize = original.iter().map(|w| w.chars().count()).sum::<usize>().max(1);
    let mut acc = 0usize;
    let mut out = Vec::with_capacity(original.len());
    for word in original {
        let start = end_ms * acc as u64 / total_chars as u64;
        acc += word.chars().count();
        let end = end_ms * acc as u64 / total_chars as u64;
        out.push(WordTiming {
            start_ms: start,
            end_ms: end.max(start + 1),
            text: (*word).to_string(),
        });
    }
    normalize(out, end_ms)
}

/// Enforces the invariants: sorted, non-overlapping, inside the audio, and
/// never an end before a start.
fn normalize(mut words: Vec<WordTiming>, fallback_end_ms: u64) -> Vec<WordTiming> {
    words.sort_by_key(|w| w.start_ms);
    let mut last_end = 0u64;
    for word in &mut words {
        word.start_ms = word.start_ms.max(last_end);
        word.end_ms = word.end_ms.max(word.start_ms + 1);
        if fallback_end_ms > 0 {
            word.end_ms = word.end_ms.min(fallback_end_ms + 50);
            word.start_ms = word.start_ms.min(word.end_ms.saturating_sub(1));
        }
        last_end = word.end_ms;
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timed(words: &[(&str, f64, f64)]) -> Vec<TimedWord> {
        words
            .iter()
            .map(|(text, start, end)| TimedWord {
                text: (*text).to_string(),
                start: *start,
                end: *end,
            })
            .collect()
    }

    #[test]
    fn tokens_keep_original_case() {
        assert_eq!(tokens("Halo, dunia! Ini uji."), vec!["Halo,", "dunia!", "Ini", "uji."]);
    }

    #[test]
    fn matches_one_to_one() {
        let original = tokens("Pada suatu hari");
        let words = match_words(&original, &timed(&[("Pada", 0.0, 0.5), ("suatu", 0.5, 1.0), ("hari", 1.0, 1.4)]), 1400);
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].text, "Pada");
        assert_eq!(words[0].start_ms, 0);
        assert_eq!(words[0].end_ms, 500);
        assert_eq!(words[2].text, "hari");
        assert_eq!(words[2].end_ms, 1400);
    }

    #[test]
    fn sorted_and_non_overlapping() {
        let original = tokens("satu dua tiga empat");
        let words = match_words(
            &original,
            &timed(&[("dua", 0.2, 0.4), ("satu", 0.0, 0.2), ("tiga", 0.4, 0.7), ("empat", 0.7, 1.0)]),
            1000,
        );
        assert_eq!(words.len(), 4);
        let mut last = 0;
        for word in &words {
            assert!(word.start_ms >= last);
            assert!(word.end_ms > word.start_ms);
            last = word.end_ms;
        }
    }

    #[test]
    fn unmatched_tokens_are_interpolated() {
        let original = tokens("harga 25 ribu");
        let words = match_words(
            &original,
            &timed(&[("harga", 0.0, 0.5), ("ribu", 1.0, 1.5)]),
            1500,
        );
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].end_ms, 500);
        assert_eq!(words[2].start_ms, 1000);
        // "25" sits between 0.5 s and 1.0 s
        assert!(words[1].start_ms >= 500 && words[1].end_ms <= 1000);
    }

    #[test]
    fn empty_alignment_falls_back_to_even_split() {
        let original = tokens("aa bb cc");
        let words = match_words(&original, &[], 3000);
        assert_eq!(words.len(), 3);
        assert_eq!(words[0].start_ms, 0);
        assert!(words[2].end_ms <= 3050);
        assert_eq!(words[1].start_ms, words[0].end_ms);
    }

    #[test]
    fn json_round_trip() {
        let words = vec![WordTiming { start_ms: 0, end_ms: 220, text: "Pada".into() }];
        let json = serde_json::to_string(&words).unwrap();
        assert_eq!(json, r#"[{"startMs":0,"endMs":220,"text":"Pada"}]"#);
        let back: Vec<WordTiming> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, words);
    }
}
