//! Speech text normalization: turns raw paragraph text into something a TTS
//! model can read without stopping or choking.
//!
//! The main defect this fixes: `split_sentences` used to cut at every dot,
//! so "Halo..." became "Halo." + "." + "." and the model stopped after the
//! first dot. Ellipses (…, ..., .., . . .), repeated !/? and stray symbols are
//! collapsed here before the text is split into sentences.
//!
//! Everything is a pure function so it is fully unit-tested.

/// Language used for the few word replacements that depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechLang {
    Indonesian,
    English,
}

impl SpeechLang {
    /// Very small heuristic for the two languages Lips targets, shared with
    /// the engine adapters: Indonesian marker words vs English ones.
    pub fn detect(text: &str) -> Self {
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
        let id = ID_WORDS.iter().filter(|w| lower.contains(**w)).count();
        let en = EN_WORDS.iter().filter(|w| lower.contains(**w)).count();
        if id >= en {
            Self::Indonesian
        } else {
            Self::English
        }
    }
}

fn is_emoji(c: char) -> bool {
    matches!(
        c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE00..=0xFE0F | 0x1F1E6..=0x1F1FF
    )
}

/// Decorative symbols that carry no spoken meaning: dropped entirely.
fn is_decorative(c: char) -> bool {
    matches!(
        c,
        '~' | '•' | '·' | '★' | '☆' | '♪' | '♫' | '※' | '◆' | '◇' | '■' | '□' | '▲' | '▼' | '►' | '◄'
            | '●' | '○' | '▪' | '▫' | '_' | '`' | '^' | '¦' | '§' | '¶'
    ) || is_emoji(c)
}

/// Maps one symbol to the words the voice should say.
fn spoken_symbol(c: char, lang: SpeechLang) -> Option<&'static str> {
    match (c, lang) {
        ('&', SpeechLang::Indonesian) => Some("dan"),
        ('&', SpeechLang::English) => Some("and"),
        ('%', SpeechLang::Indonesian) => Some("persen"),
        ('%', SpeechLang::English) => Some("percent"),
        ('°', _) => Some("derajat"),
        ('+', _) => Some("plus"),
        ('=', _) => Some("sama dengan"),
        ('×', _) => Some("kali"),
        ('→', _) => Some("menjadi"),
        ('←', _) => Some("dari"),
        _ => None,
    }
}

/// Full-width punctuation to ASCII.
fn to_ascii_punct(c: char) -> char {
    match c {
        '！' => '!',
        '？' => '?',
        '，' => ',',
        '。' => '.',
        '：' => ':',
        '；' => ';',
        '（' => '(',
        '）' => ')',
        '「' | '」' | '『' | '』' => '"',
        '、' => ',',
        '～' => '~',
        other => other,
    }
}

/// Collapses runs of the same or mixed sentence punctuation:
/// `...`, `…`, `..`, `. . .` -> one `.`; `!!!`/`!!` -> `!`; `??` -> `?`;
/// `!?`/`?!` -> `?`; repeated commas/colons/semicolons -> one.
fn collapse_punctuation(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '.' || c == '…' {
            // Collect a run of dots / ellipsis chars, allowing spaces between.
            let mut j = i;
            let mut dots = 0;
            while j < chars.len() {
                match chars[j] {
                    '.' => {
                        dots += 1;
                        j += 1;
                    }
                    '…' => {
                        dots += 3;
                        j += 1;
                    }
                    ' ' | '\u{00a0}' => {
                        // Only skip a space if another dot follows.
                        let mut k = j;
                        while k < chars.len() && (chars[k] == ' ' || chars[k] == '\u{00a0}') {
                            k += 1;
                        }
                        if k < chars.len() && (chars[k] == '.' || chars[k] == '…') {
                            j = k;
                        } else {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            if dots >= 2 {
                // Ellipsis: continue the sentence with a comma when text
                // follows in the same paragraph, end it with a dot otherwise.
                let rest = chars[j..].iter().collect::<String>();
                let more_text = rest.chars().any(|c| c.is_alphanumeric());
                out.push(if more_text { ',' } else { '.' });
                // Keep at most one space after the punctuation.
                while j < chars.len() && chars[j] == ' ' {
                    j += 1;
                }
                out.push(' ');
                i = j;
                continue;
            }
            out.push('.');
            i += 1;
            continue;
        }
        if c == '!' || c == '?' {
            let mut j = i;
            let mut bang = false;
            let mut ask = false;
            while j < chars.len() {
                match chars[j] {
                    '!' => {
                        bang = true;
                        j += 1;
                    }
                    '?' => {
                        ask = true;
                        j += 1;
                    }
                    ' ' => {
                        // Skip a space only when another !/? follows.
                        let mut k = j;
                        while k < chars.len() && chars[k] == ' ' {
                            k += 1;
                        }
                        if k < chars.len() && (chars[k] == '!' || chars[k] == '?') {
                            j = k;
                        } else {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            out.push(if ask { '?' } else if bang { '!' } else { c });
            i = j;
            continue;
        }
        if c == ',' || c == ';' || c == ':' {
            let mut j = i;
            while j < chars.len() && (chars[j] == ',' || chars[j] == ';' || chars[j] == ':') {
                j += 1;
            }
            // Remove a space right before the punctuation ("Halo ,, dunia" ->
            // "Halo, dunia") and push the punctuation once.
            while out.ends_with(' ') {
                out.pop();
            }
            out.push(c);
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Main entry point: language-aware normalization for TTS.
///
/// 1. markup/entities, zero-width and control characters
/// 2. full-width punctuation to ASCII
/// 3. decorative symbols removed, spoken symbols expanded
/// 4. ellipsis / repeated punctuation collapsed
/// 5. whitespace collapsed, dangling punctuation at the start removed
pub fn normalize_for_speech(raw: &str, lang: SpeechLang) -> String {
    // Entities first, so "&amp;" does not become "dan amp".
    let decoded = raw
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">");

    // Strip markup tags (<b>, <i>, ...), keeping real text.
    let mut no_tags = String::with_capacity(decoded.len());
    let mut in_tag = false;
    for ch in decoded.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => no_tags.push(ch),
        }
    }

    let mut text = String::with_capacity(no_tags.len());
    for ch in no_tags.chars() {
        let ch = to_ascii_punct(ch);
        match ch {
            '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '\u{00AD}' => continue,
            '\u{00A0}' | '\t' | '\r' | '\n' => text.push(' '),
            '\u{2018}' | '\u{2019}' | '\u{2032}' => text.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{2033}' => text.push('"'),
            '\u{2014}' | '\u{2015}' => text.push_str(" - "),
            '\u{2013}' => text.push('-'),
            c if is_decorative(c) => {}
            c => {
                if let Some(words) = spoken_symbol(c, lang) {
                    text.push(' ');
                    text.push_str(words);
                    text.push(' ');
                } else {
                    text.push(c);
                }
            }
        }
    }

    let collapsed = collapse_punctuation(&text);

    // Whitespace cleanup and removal of leading punctuation left over from
    // collapsed runs (e.g. a lone "." starting a chunk).
    let mut out = String::with_capacity(collapsed.len());
    let mut last_space = false;
    for ch in collapsed.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            // No space before punctuation.
            if matches!(ch, ',' | '.' | '!' | '?' | ';' | ':') && out.ends_with(' ') {
                out.pop();
            }
            out.push(ch);
            last_space = false;
        }
    }
    let trimmed = out.trim();
    let trimmed = trimmed.trim_start_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ' '));
    trimmed
        .replace(" - - ", " - ")
        .replace("--", " - ")
        .replace("- -", "-")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> String {
        normalize_for_speech(text, SpeechLang::Indonesian)
    }

    #[test]
    fn collapses_ellipsis_into_one_mark() {
        assert_eq!(id("Halo..."), "Halo.");
        assert_eq!(id("Halo…"), "Halo.");
        assert_eq!(id("Halo.."), "Halo.");
        assert_eq!(id("Halo...."), "Halo.");
        assert_eq!(id("Halo . . ."), "Halo.");
        // Ellipsis in the middle keeps the sentence going.
        assert_eq!(id("Aku... tidak tahu"), "Aku, tidak tahu");
        assert_eq!(id("Aku… tidak tahu"), "Aku, tidak tahu");
    }

    #[test]
    fn collapses_repeated_exclamation_and_question() {
        assert_eq!(id("Wow!!!"), "Wow!");
        assert_eq!(id("Apa??"), "Apa?");
        assert_eq!(id("Serius!?"), "Serius?");
        assert_eq!(id("Hah?!?!"), "Hah?");
        assert_eq!(id("Apa ini.. benar?"), "Apa ini, benar?");
    }

    #[test]
    fn removes_decorative_symbols() {
        assert_eq!(id("Halo ~ dunia ★"), "Halo dunia");
        assert_eq!(id("◄ bab 1 ►"), "bab 1");
        assert_eq!(id("Song ♪ title"), "Song title");
    }

    #[test]
    fn expands_spoken_symbols_per_language() {
        assert_eq!(id("Roti & susu"), "Roti dan susu");
        assert_eq!(
            normalize_for_speech("Bread & milk", SpeechLang::English),
            "Bread and milk"
        );
        assert_eq!(id("Diskon 50%"), "Diskon 50 persen");
        assert_eq!(
            normalize_for_speech("50% off", SpeechLang::English),
            "50 percent off"
        );
    }

    #[test]
    fn decodes_entities_and_strips_tags() {
        assert_eq!(id("<b>Halo</b> &amp; dunia"), "Halo dan dunia");
        assert_eq!(id("a&nbsp;b"), "a b");
    }

    #[test]
    fn normalizes_full_width_punctuation() {
        assert_eq!(id("Halo！ Apa kabar？"), "Halo! Apa kabar?");
    }

    #[test]
    fn removes_zero_width_and_soft_hyphen() {
        assert_eq!(id("Hal\u{200b}o hi\u{00ad}dup"), "Halo hidup");
    }

    #[test]
    fn keeps_numbers_intact() {
        assert_eq!(id("Harganya Rp 10.000, 99,99%"), "Harganya Rp 10.000, 99,99 persen");
        assert_eq!(id("Pukul 12:30 kita pergi"), "Pukul 12:30 kita pergi");
    }

    #[test]
    fn drops_leading_punctuation_and_collapses_spaces() {
        assert_eq!(id("... Halo"), "Halo");
        assert_eq!(id("Halo     dunia"), "Halo dunia");
    }

    #[test]
    fn detects_language() {
        assert_eq!(SpeechLang::detect("Dia tidak tahu bahwa saya ada di sini"), SpeechLang::Indonesian);
        assert_eq!(SpeechLang::detect("He did not know that the letter was here"), SpeechLang::English);
    }
}
