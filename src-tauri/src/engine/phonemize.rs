//! Phonemization for Piper models.
//!
//! Primary path: the pure-Rust port of eSpeak NG (`espeak-ng` crate), the same
//! phonemizer Piper models are trained on. It handles Indonesian (`id`) and
//! English (`en-us`) word pronunciation properly (e.g. "enam" → `ˈenam`,
//! not a letter-by-letter guess).
//!
//! Fallback path: the earlier rule-based G2P stays available if the espeak-ng
//! engine fails to initialize, so synthesis never hard-fails because of the
//! phonemizer.

use std::sync::Mutex;

/// Which language front-end to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Indonesian,
    English,
}

impl Lang {
    pub fn from_family(family: &str) -> Self {
        if family.eq_ignore_ascii_case("id") {
            Lang::Indonesian
        } else {
            Lang::English
        }
    }

    /// eSpeak NG voice name for this language.
    pub fn espeak_voice(&self) -> &'static str {
        match self {
            Lang::Indonesian => "id",
            Lang::English => "en-us",
        }
    }
}

/// Converts text to a flat IPA phoneme string (words separated by spaces),
/// using eSpeak NG, falling back to the rule-based G2P if eSpeak NG cannot
/// be initialized.
pub fn phonemize(text: &str, lang: Lang) -> String {
    if let Ok(ipa) = phonemize_espeak(text, lang) {
        if !ipa.trim().is_empty() {
            return ipa;
        }
    }
    phonemize_fallback(text, lang)
}

/// Translates text with the pure-Rust eSpeak NG port.
fn phonemize_espeak(text: &str, lang: Lang) -> Result<String, String> {
    let espeak = espeak_engine(lang)?;
    let guard = espeak.lock().map_err(|_| "espeak lock poisoned".to_string())?;
    let ipa = guard
        .text_to_phonemes(text)
        .map_err(|e| format!("espeak-ng: {e}"))?;
    Ok(ipa)
}

/// One eSpeak NG engine per language, initialized lazily. The engine holds
/// the voice selection, so a lock per call keeps calls serialized safely.
fn espeak_engine(lang: Lang) -> Result<&'static Mutex<espeak_ng::EspeakNg>, String> {
    use std::sync::OnceLock as Once;
    static ID: Once<Option<Mutex<espeak_ng::EspeakNg>>> = Once::new();
    static EN: Once<Option<Mutex<espeak_ng::EspeakNg>>> = Once::new();

    let cell = match lang {
        Lang::Indonesian => &ID,
        Lang::English => &EN,
    };
    let engine = cell.get_or_init(|| match espeak_ng::EspeakNg::new(lang.espeak_voice()) {
        Ok(engine) => Some(Mutex::new(engine)),
        Err(_) => None,
    });
    engine
        .as_ref()
        .ok_or_else(|| format!("could not initialize espeak-ng voice {}", lang.espeak_voice()))
}

// ---------------------------------------------------------------------------
// Rule-based fallback (used only if eSpeak NG is unavailable)
// ---------------------------------------------------------------------------

fn phonemize_fallback(text: &str, lang: Lang) -> String {
    let lower = text.to_lowercase();
    let mut out = String::new();
    for word in tokenize(&lower) {
        let phon = match word {
            Token::Word(w) => match lang {
                Lang::Indonesian => phonemize_indonesian(&w),
                Lang::English => phonemize_english(&w),
            },
            Token::Punct(p) => p.to_string(),
        };
        if phon.is_empty() {
            continue;
        }
        if !out.is_empty() && !matches!(phon.chars().next(), Some('.' | ',' | '!' | '?' | ';' | ':')) {
            out.push(' ');
        }
        out.push_str(&phon);
    }
    out
}

enum Token {
    Word(String),
    Punct(char),
}

fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '\'' || ch == '-' {
            word.push(ch);
        } else {
            if !word.is_empty() {
                tokens.push(Token::Word(std::mem::take(&mut word)));
            }
            if matches!(ch, '.' | ',' | '!' | '?' | ';' | ':') {
                tokens.push(Token::Punct(ch));
            }
        }
    }
    if !word.is_empty() {
        tokens.push(Token::Word(word));
    }
    tokens
}

fn phonemize_indonesian(word: &str) -> String {
    let chars: Vec<char> = word.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let pair = format!("{c}{}", next.unwrap_or(' '));
        match pair.as_str() {
            "ng" => {
                out.push('ŋ');
                i += 2;
            }
            "ny" => {
                out.push('ɲ');
                i += 2;
            }
            "sy" => {
                out.push('ʃ');
                i += 2;
            }
            "kh" => {
                out.push('x');
                i += 2;
            }
            "dh" | "th" => {
                out.push(if pair == "dh" { 'd' } else { 't' });
                i += 2;
            }
            _ => {
                match c {
                    'a' | 'e' | 'i' | 'o' | 'u' | 'r' | 'h' | 'k' | 'l' | 'm' | 'n' | 'p'
                    | 's' | 't' | 'b' | 'd' | 'f' | 'w' | 'z' => out.push(c),
                    'c' => out.push_str("tʃ"),
                    'g' => out.push('ɡ'),
                    'j' => out.push_str("dʒ"),
                    'y' => out.push('j'),
                    'q' => out.push('k'),
                    'x' => out.push_str("ks"),
                    'v' => out.push('f'),
                    d @ '0'..='9' => out.push(d),
                    _ => {}
                }
                i += 1;
            }
        }
    }
    out
}

const ENGLISH_EXCEPTIONS: &[(&str, &str)] = &[
    ("a", "ə"),
    ("the", "ðə"),
    ("to", "tu"),
    ("of", "ʌv"),
    ("and", "ænd"),
    ("is", "ɪz"),
    ("are", "ɑɹ"),
    ("was", "wʌz"),
    ("were", "wɜɹ"),
    ("have", "hæv"),
    ("has", "hæz"),
    ("one", "wʌn"),
    ("two", "tu"),
    ("once", "wʌns"),
    ("you", "ju"),
    ("your", "jɔɹ"),
    ("i", "aɪ"),
    ("he", "hi"),
    ("she", "ʃi"),
    ("we", "wi"),
    ("they", "ðeɪ"),
    ("said", "sɛd"),
    ("says", "sɛz"),
    ("does", "dʌz"),
    ("done", "dʌn"),
    ("gone", "ɡɔn"),
    ("come", "kʌm"),
    ("some", "sʌm"),
    ("love", "lʌv"),
    ("give", "ɡɪv"),
    ("live", "lɪv"),
    ("know", "noʊ"),
    ("no", "noʊ"),
    ("now", "naʊ"),
    ("how", "haʊ"),
    ("where", "wɛɹ"),
    ("there", "ðɛɹ"),
    ("their", "ðɛɹ"),
    ("here", "hɪɹ"),
    ("what", "wʌt"),
    ("who", "hu"),
    ("why", "waɪ"),
    ("would", "wʊd"),
    ("could", "kʊd"),
    ("should", "ʃʊd"),
    ("people", "pipəl"),
    ("because", "bɪkʌz"),
    ("through", "θru"),
    ("thought", "θɔt"),
    ("though", "ðoʊ"),
    ("throughout", "θruaʊt"),
    ("laugh", "læf"),
    ("enough", "ɪnʌf"),
    ("cough", "kɔf"),
    ("rough", "ɹʌf"),
    ("tough", "tʌf"),
    ("half", "hæf"),
    ("talk", "tɔk"),
    ("walk", "wɔk"),
    ("world", "wɜɹld"),
    ("word", "wɜɹd"),
    ("work", "wɜɹk"),
    ("turn", "tɜɹn"),
    ("music", "mjuzɪk"),
    ("about", "əbaʊt"),
];

fn phonemize_english(word: &str) -> String {
    if let Some((_, ipa)) = ENGLISH_EXCEPTIONS.iter().find(|(w, _)| *w == word) {
        return (*ipa).to_string();
    }

    let chars: Vec<char> = word.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    let vowel_at = |idx: usize| -> bool {
        matches!(chars.get(idx), Some('a' | 'e' | 'i' | 'o' | 'u' | 'y'))
    };
    let silent_e = chars.len() > 2 && chars.last() == Some(&'e') && !vowel_at(chars.len() - 2);

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let pair = format!("{c}{}", next.unwrap_or(' '));
        match pair.as_str() {
            "th" => {
                out.push('θ');
                i += 2;
                continue;
            }
            "sh" => {
                out.push('ʃ');
                i += 2;
                continue;
            }
            "ch" => {
                out.push_str("tʃ");
                i += 2;
                continue;
            }
            "ph" => {
                out.push('f');
                i += 2;
                continue;
            }
            "wh" => {
                out.push('w');
                i += 2;
                continue;
            }
            "ck" => {
                out.push('k');
                i += 2;
                continue;
            }
            "ng" => {
                out.push('ŋ');
                i += 2;
                continue;
            }
            "qu" => {
                out.push_str("kw");
                i += 2;
                continue;
            }
            _ => {}
        }

        match c {
            'a' => {
                let val = if silent_e {
                    "eɪ"
                } else if next == Some('r') {
                    "ɑ"
                } else {
                    "æ"
                };
                out.push_str(val);
            }
            'e' => {
                let val = if silent_e && i == chars.len() - 1 {
                    ""
                } else if next == Some('r') {
                    "ɜ"
                } else {
                    "ɛ"
                };
                out.push_str(val);
            }
            'i' => {
                let val = if silent_e { "aɪ" } else { "ɪ" };
                out.push_str(val);
            }
            'o' => {
                let val = if silent_e {
                    "oʊ"
                } else if next == Some('r') {
                    "ɔ"
                } else {
                    "ɑ"
                };
                out.push_str(val);
            }
            'u' => {
                let val = if silent_e { "ju" } else { "ʌ" };
                out.push_str(val);
            }
            'y' => out.push('i'),
            'c' => {
                if matches!(next, Some('e' | 'i' | 'y')) {
                    out.push('s')
                } else {
                    out.push('k')
                }
            }
            'g' => out.push('ɡ'),
            'j' => out.push_str("dʒ"),
            'x' => out.push_str("ks"),
            'h' => out.push('h'),
            'r' => out.push('ɹ'),
            'b' | 'd' | 'f' | 'k' | 'l' | 'm' | 'n' | 'p' | 's' | 't' | 'v' | 'w' | 'z' => {
                out.push(c)
            }
            'q' => out.push('k'),
            d @ '0'..='9' => out.push(d),
            _ => {}
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Symbols present in both the Indonesian and English Piper id maps
    /// (checked against the published `.onnx.json` files).
    const PIPER_SYMBOLS: &[char] = &[
        'a', 'b', 'c', 'd', 'e', 'f', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's',
        't', 'u', 'v', 'w', 'x', 'y', 'z', 'æ', 'ç', 'ð', 'ø', 'ŋ', 'ɐ', 'ɑ', 'ɔ', 'ə', 'ɚ', 'ɛ',
        'ɜ', 'ɡ', 'ɪ', 'ɲ', 'ɹ', 'ʃ', 'ʊ', 'ʌ', 'ʒ', 'θ', 'ˈ', 'ˌ', 'ː', ' ', '.', ',', '!', '?',
        '0', '1', '2', '3', '4', '5', '6', '7', '8', '9',
    ];

    fn unknown_symbols(ipa: &str) -> HashSet<char> {
        let known: HashSet<char> = PIPER_SYMBOLS.iter().copied().collect();
        ipa.chars().filter(|c| !known.contains(c)).collect()
    }

    #[test]
    fn espeak_indonesian_pronounces_vowels() {
        // The bug that triggered espeak-ng: "enam" must not sound like "eka".
        let enam = phonemize("enam", Lang::Indonesian);
        let eka = phonemize("eka", Lang::Indonesian);
        assert_ne!(enam, eka, "enam={enam} eka={eka}");
        assert!(enam.contains('e'), "enam should contain e: {enam}");
        assert!(enam.contains('m'), "enam should contain m: {enam}");
        assert!(!enam.contains('k'), "enam must not contain k: {enam}");
    }

    #[test]
    fn espeak_indonesian_basic_words() {
        let ipa = phonemize("makan", Lang::Indonesian);
        assert!(ipa.contains('m') && ipa.contains('a') && ipa.contains('k') && ipa.contains('n'), "{ipa}");
    }

    #[test]
    fn espeak_indonesian_digraphs() {
        let ipa = phonemize("bangsa", Lang::Indonesian);
        assert!(ipa.contains('ŋ'), "ng should be ŋ: {ipa}");
        let ipa2 = phonemize("nyanyi", Lang::Indonesian);
        assert!(ipa2.contains('ɲ'), "ny should be ɲ: {ipa2}");
    }

    #[test]
    fn espeak_english_basic_words() {
        let ipa = phonemize("the quick brown fox jumps over the lazy dog", Lang::English);
        assert!(ipa.contains('ð') || ipa.contains('θ'), "IPA expected: {ipa}");
        assert!(!ipa.trim().is_empty());
    }

    #[test]
    fn espeak_known_phonemes_only() {
        let id_ipa = phonemize("Selamat pagi, nama saya an0ym dan saya suka membaca buku.", Lang::Indonesian);
        let en_ipa = phonemize("The quick brown fox jumps over the lazy dog, then thought about it.", Lang::English);
        for ipa in [&id_ipa, &en_ipa] {
            let unknown = unknown_symbols(ipa);
            assert!(unknown.is_empty(), "unknown symbols: {unknown:?} in {ipa}");
        }
    }

    #[test]
    fn fallback_rules_still_work() {
        // Directly exercise the rule-based fallback.
        assert_eq!(phonemize_fallback("makan", Lang::Indonesian), "makan");
        assert_eq!(phonemize_fallback("ngopi", Lang::Indonesian), "ŋopi");
        assert_eq!(phonemize_fallback("nyanyi", Lang::Indonesian), "ɲaɲi");
        assert_eq!(phonemize_fallback("saya", Lang::Indonesian), "saja");
        assert_eq!(phonemize_fallback("cicak", Lang::Indonesian), "tʃitʃak");
        assert_eq!(phonemize_fallback("jalan", Lang::Indonesian), "dʒalan");
        assert_eq!(phonemize_fallback("the", Lang::English), "ðə");
        assert_eq!(phonemize_fallback("think", Lang::English), "θɪnk");
        assert_eq!(phonemize_fallback("ship", Lang::English), "ʃɪp");
    }

    #[test]
    fn punctuation_is_preserved() {
        let ipa = phonemize("Halo, dunia.", Lang::Indonesian);
        assert!(ipa.contains(','));
        assert!(ipa.contains('.'));
    }

    #[test]
    fn lang_family_mapping() {
        assert_eq!(Lang::from_family("id"), Lang::Indonesian);
        assert_eq!(Lang::from_family("en"), Lang::English);
        assert_eq!(Lang::from_family("en_US"), Lang::English);
        assert_eq!(Lang::Indonesian.espeak_voice(), "id");
        assert_eq!(Lang::English.espeak_voice(), "en-us");
    }
}
