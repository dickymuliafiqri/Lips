//! Phonemization without a system espeak binary.
//!
//! Piper models are trained on espeak-ng IPA output (Indonesian: `id`,
//! English: `en-us`). No Rust espeak-ng binding builds on Windows without
//! shipping the espeak data, so this module implements a pragmatic
//! grapheme-to-phoneme front-end:
//!
//! * Indonesian spelling is close to phonemic, so it gets a full rule set.
//! * English gets letter rules plus a small exception dictionary.
//!
//! Output is IPA using the characters the Piper `phoneme_id_map` contains
//! (see `PiperConfig`). Stress marks are optional: the `phoneme_id_map` is the
//! source of truth, so a missing symbol is simply skipped by the caller.

/// Which rule set to use.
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
}

/// Converts text to a flat IPA phoneme string (words separated by spaces).
pub fn phonemize(text: &str, lang: Lang) -> String {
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

/// Vowel phonemes are long by default in open syllables (Piper's Indonesian
/// model has no length mark, so we keep the plain vowels it knows).
fn push_clean(out: &mut String, phoneme: &str) {
    out.push_str(phoneme);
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
                push_clean(&mut out, "ŋ");
                i += 2;
            }
            "ny" => {
                push_clean(&mut out, "ɲ");
                i += 2;
            }
            "sy" => {
                push_clean(&mut out, "ʃ");
                i += 2;
            }
            "kh" => {
                push_clean(&mut out, "x");
                i += 2;
            }
            "dh" => {
                push_clean(&mut out, "d");
                i += 2;
            }
            "th" => {
                push_clean(&mut out, "t");
                i += 2;
            }
            _ => {
                match c {
                    'a' => out.push('a'),
                    'e' => out.push('e'),
                    'i' => out.push('i'),
                    'o' => out.push('o'),
                    'u' => out.push('u'),
                    // `c` is /tʃ/ and `j` is /dʒ/ in Indonesian (espeak IPA).
                    'c' => out.push_str("tʃ"),
                    'g' => out.push('ɡ'),
                    'j' => out.push_str("dʒ"),
                    'y' => out.push('j'),
                    'q' => out.push('k'),
                    'x' => out.push_str("ks"),
                    'v' => out.push('f'),
                    'r' => out.push('r'),
                    'h' => out.push('h'),
                    'k' => out.push('k'),
                    'l' => out.push('l'),
                    'm' => out.push('m'),
                    'n' => out.push('n'),
                    'p' => out.push('p'),
                    's' => out.push('s'),
                    't' => out.push('t'),
                    'b' => out.push('b'),
                    'd' => out.push('d'),
                    'f' => out.push('f'),
                    'w' => out.push('w'),
                    'z' => out.push('z'),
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
                out.push_str("w");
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
                let val = if silent_e {
                    "aɪ"
                } else {
                    "ɪ"
                };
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
                let val = if silent_e {
                    "ju"
                } else {
                    "ʌ"
                };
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
    fn indonesian_basic_words() {
        assert_eq!(phonemize("makan", Lang::Indonesian), "makan");
        assert_eq!(phonemize("ngopi", Lang::Indonesian), "ŋopi");
        assert_eq!(phonemize("nyanyi", Lang::Indonesian), "ɲaɲi");
        assert_eq!(phonemize("saya", Lang::Indonesian), "saja");
        assert_eq!(phonemize("cicak", Lang::Indonesian), "tʃitʃak");
        assert_eq!(phonemize("jalan", Lang::Indonesian), "dʒalan");
    }

    #[test]
    fn indonesian_known_phonemes_only() {
        // Multi-character phonemes (ʦ, ʤ, ʧ) are not in PIPER_SYMBOLS on
        // purpose: the Indonesian model does not carry them, so the id map
        // filter in the adapter drops them instead of feeding unknown ids.
        let ipa = phonemize(
            "Selamat pagi, nama saya an0ym dan saya suka membaca buku.",
            Lang::Indonesian,
        );
        let unknown = unknown_symbols(&ipa);
        assert!(unknown.is_empty(), "unknown symbols: {unknown:?} in {ipa}");
    }

    #[test]
    fn indonesian_digraphs() {
        assert_eq!(phonemize("bangsa", Lang::Indonesian), "baŋsa");
        assert_eq!(phonemize("syarat", Lang::Indonesian), "ʃarat");
        assert_eq!(phonemize("khawatir", Lang::Indonesian), "xawatir");
    }

    #[test]
    fn english_known_phonemes_only() {
        let ipa = phonemize(
            "The quick brown fox jumps over the lazy dog, then thought about it.",
            Lang::English,
        );
        let unknown = unknown_symbols(&ipa);
        assert!(unknown.is_empty(), "unknown symbols: {unknown:?} in {ipa}");
    }

    #[test]
    fn english_exceptions_and_digraphs() {
        assert_eq!(phonemize("the", Lang::English), "ðə");
        assert_eq!(phonemize("think", Lang::English), "θɪnk");
        assert_eq!(phonemize("ship", Lang::English), "ʃɪp");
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
    }
}
