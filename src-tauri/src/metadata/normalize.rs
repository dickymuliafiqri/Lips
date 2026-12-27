//! Query/title normalization and similarity used to rank metadata results.
//!
//! Kept dependency-free so it can be unit-tested without network access.

/// Trims, collapses whitespace and strips wrapping quotes.
pub fn normalize_query(query: &str) -> String {
    let trimmed = query.trim().trim_matches(|c| c == '"' || c == '\'' || c == '“' || c == '”');
    trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Query variants tried in order by each provider (max 3).
///
/// Real-world example: "My Gift Lvl 9999 Unlimited Gacha: Backstabbed in a
/// Backwater Dungeon, I'm Out for Revenge!" is found by Open Library as-is,
/// while "mugen gacha" or the kanji title are not found there at all, so the
/// prefix before the subtitle is the useful fallback.
pub fn query_chain(query: &str) -> Vec<String> {
    let full = normalize_query(query);
    let mut out: Vec<String> = Vec::new();
    if full.len() >= 2 {
        out.push(full.clone());
    }
    // Part before a subtitle separator: ":", " - ", "(", "[".
    let mut before = full.split([':', '(', '[']).next().unwrap_or(&full).trim().to_string();
    before = before.split(" - ").next().unwrap_or(&before).trim().to_string();
    if before.len() >= 2 && before != full {
        out.push(before);
    }
    // First six words, for very long titles.
    let words: Vec<&str> = full.split_whitespace().collect();
    if words.len() > 6 {
        let short = words[..6].join(" ");
        if !out.contains(&short) {
            out.push(short);
        }
    }
    out.truncate(3);
    out
}

/// Lowercase, strips punctuation, keeps letters/digits and single spaces.
pub fn normalize_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut last_space = true;
    for ch in title.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

/// Main title without the subtitle ("Backstabbed in a Backwater Dungeon").
pub fn base_title(title: &str) -> String {
    let cut = title.split([':', '(', '[']).next().unwrap_or(title);
    let cut = cut.split(" - ").next().unwrap_or(cut);
    normalize_title(cut)
}

fn tokens(text: &str) -> std::collections::HashSet<&str> {
    text.split_whitespace().collect()
}

/// Jaccard similarity of the token sets, 0..1.
pub fn token_jaccard(a: &str, b: &str) -> f64 {
    let ta = tokens(a);
    let tb = tokens(b);
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    let union = ta.union(&tb).count() as f64;
    inter / union
}

/// How well `title` matches the user's `query`: 1.0 exact, 0.95 same main
/// title, 0.8 prefix, 0.7 containment, else token Jaccard.
pub fn title_similarity(query: &str, title: &str) -> f64 {
    let q = normalize_title(query);
    let t = normalize_title(title);
    if q.is_empty() || t.is_empty() {
        return 0.0;
    }
    if q == t {
        return 1.0;
    }
    let qb = base_title(query);
    let tb = base_title(title);
    if !qb.is_empty() && qb == tb {
        return 0.95;
    }
    if t.starts_with(&q) || q.starts_with(&t) {
        return 0.8;
    }
    if t.contains(&q) || q.contains(&t) {
        return 0.7;
    }
    token_jaccard(&q, &t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_spacing_and_quotes() {
        assert_eq!(normalize_query("  \"Gacha   9999\"  "), "Gacha 9999");
        assert_eq!(normalize_query("   "), "");
    }

    #[test]
    fn builds_fallback_chain() {
        let chain = query_chain(
            "My Gift Lvl 9999 Unlimited Gacha: Backstabbed in a Backwater Dungeon, I'm Out for Revenge!",
        );
        assert_eq!(chain[0], "My Gift Lvl 9999 Unlimited Gacha: Backstabbed in a Backwater Dungeon, I'm Out for Revenge!");
        assert_eq!(chain[1], "My Gift Lvl 9999 Unlimited Gacha");
        assert!(chain.len() <= 3);
        assert_eq!(query_chain("gacha"), vec!["gacha"]);
        assert!(query_chain(" ").is_empty());
    }

    #[test]
    fn normalizes_titles() {
        assert_eq!(normalize_title("  Gacha: Tak Hingga!! "), "gacha tak hingga");
        assert_eq!(normalize_title("信じていた仲間達"), "信じていた仲間達");
        assert_eq!(base_title("Backstabbed in a Backwater Dungeon: My Party Tried to Kill Me"), "backstabbed in a backwater dungeon");
    }

    #[test]
    fn similarity_orders_exact_before_prefix_before_partial() {
        let query = "my gift lvl 9999 unlimited gacha";
        let exact = title_similarity(query, "My Gift Lvl 9999 Unlimited Gacha");
        let prefix = title_similarity(query, "My Gift Lvl 9999 Unlimited Gacha: Backstabbed in a Backwater Dungeon");
        let other = title_similarity(query, "Gacha Sovereign");
        assert_eq!(exact, 1.0);
        assert!(prefix >= 0.8, "prefix {prefix}");
        assert!(prefix > other, "prefix {prefix} other {other}");
        assert!(other < 0.5, "other {other}");
    }

    #[test]
    fn jaccard_handles_empty() {
        assert_eq!(token_jaccard("", "a b"), 0.0);
        assert_eq!(token_jaccard("a b", "a b"), 1.0);
        assert!((token_jaccard("a b c", "a b") - 0.6666).abs() < 0.01);
    }
}
