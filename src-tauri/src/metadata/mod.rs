//! Metadata search: public book/novel catalogues queried when a novel is
//! added, so the cover, author and other fields can be filled automatically.
//!
//! Providers are independent and best-effort: one failing source never fails
//! the whole search. All requests go through Rust (no CORS, works while the
//! webview is paused) and every lookup is logged under `lips::metadata`.

pub mod anilist;
pub mod normalize;
pub mod openlibrary;
pub mod webnovel;

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::logging::{self, Level};

/// One suggestion shown in the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataSuggestion {
    /// "{source}:{externalId}", stable across searches.
    pub id: String,
    pub source: String,
    pub title: String,
    /// Kanji / romaji title when the source has one.
    pub title_original: Option<String>,
    pub author: Option<String>,
    pub year: Option<i64>,
    pub cover_url: Option<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub language: Option<String>,
    pub external_url: Option<String>,
    pub score: f64,
}

impl MetadataSuggestion {
    pub fn new(source: &str, external_id: &str, title: impl Into<String>) -> Self {
        Self {
            id: format!("{source}:{external_id}"),
            source: source.to_string(),
            title: title.into(),
            title_original: None,
            author: None,
            year: None,
            cover_url: None,
            description: None,
            genres: Vec::new(),
            language: None,
            external_url: None,
            score: 0.0,
        }
    }
}

/// Provider metadata for the settings UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub requires_key: bool,
    pub docs_url: &'static str,
    pub description: &'static str,
}

pub const SOURCES: &[SourceInfo] = &[
    SourceInfo {
        id: "openlibrary",
        name: "Open Library",
        requires_key: false,
        docs_url: "https://openlibrary.org/developers/api",
        description: "Published books with ISBN, authors and covers.",
    },
    SourceInfo {
        id: "anilist",
        name: "AniList",
        requires_key: false,
        docs_url: "https://docs.anilist.co",
        description: "Light novels and manga, including original Japanese titles.",
    },
    SourceInfo {
        id: "webnovel",
        name: "WebNovel",
        requires_key: false,
        docs_url: "https://www.webnovel.com",
        description: "Serialized web novels with covers and tags.",
    },
];

pub const DEFAULT_SOURCES: &[&str] = &["openlibrary", "anilist", "webnovel"];

/// Per-provider minimum interval between two requests.
fn throttle_ms(source: &str) -> u64 {
    match source {
        "openlibrary" => 1000,
        "anilist" => 1500,
        "webnovel" => 1500,
        _ => 1000,
    }
}

fn provider_weight(source: &str) -> f64 {
    match source {
        "openlibrary" | "anilist" => 1.0,
        "webnovel" => 0.8,
        _ => 0.9,
    }
}

const CACHE_TTL: Duration = Duration::from_secs(600);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

struct CacheEntry {
    at: Instant,
    results: Vec<MetadataSuggestion>,
}

/// Shared HTTP client + throttle state + in-memory cache.
pub struct MetadataSearch {
    client: reqwest::Client,
    last_call: Mutex<HashMap<String, Instant>>,
    cache: Mutex<HashMap<String, CacheEntry>>,
}

impl Default for MetadataSearch {
    fn default() -> Self {
        Self::new()
    }
}

impl MetadataSearch {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .user_agent("Lips/0.1 (audiobook metadata search)")
            .timeout(REQUEST_TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            last_call: Mutex::new(HashMap::new()),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    /// Blocks until this provider may be called again, then reserves the next
    /// slot (simple per-source scheduler).
    async fn respect_throttle(&self, source: &str) {
        let wait = {
            let mut guard = match self.last_call.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            let now = Instant::now();
            let interval = Duration::from_millis(throttle_ms(source));
            let next_allowed = guard.get(source).copied().unwrap_or(now);
            if next_allowed > now {
                guard.insert(source.to_string(), next_allowed + interval);
                next_allowed - now
            } else {
                guard.insert(source.to_string(), now + interval);
                Duration::ZERO
            }
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }

    fn cache_get(&self, key: &str) -> Option<Vec<MetadataSuggestion>> {
        let guard = self.cache.lock().ok()?;
        let entry = guard.get(key)?;
        if entry.at.elapsed() > CACHE_TTL {
            return None;
        }
        Some(entry.results.clone())
    }

    fn cache_put(&self, key: String, results: Vec<MetadataSuggestion>) {
        if let Ok(mut guard) = self.cache.lock() {
            if guard.len() > 200 {
                guard.retain(|_, entry| entry.at.elapsed() <= CACHE_TTL);
            }
            guard.insert(key, CacheEntry { at: Instant::now(), results });
        }
    }

    /// Runs every enabled provider in parallel and returns ranked suggestions.
    pub async fn search(
        &self,
        query: &str,
        limit: usize,
        sources: Option<Vec<String>>,
    ) -> Vec<MetadataSuggestion> {
        let chain = normalize::query_chain(query);
        if chain.is_empty() {
            return Vec::new();
        }
        let limit = limit.clamp(1, 25);
        let mut enabled: Vec<&'static str> = DEFAULT_SOURCES.to_vec();
        if let Some(requested) = sources {
            let wanted: Vec<String> = requested.iter().map(|s| s.to_lowercase()).collect();
            enabled = SOURCES
                .iter()
                .filter(|info| wanted.contains(&info.id.to_string()))
                .map(|info| info.id)
                .collect();
            if enabled.is_empty() {
                enabled = DEFAULT_SOURCES.to_vec();
            }
        }

        let cache_key = format!("{}|{}", chain[0].to_lowercase(), enabled.join(","));
        if let Some(hit) = self.cache_get(&cache_key) {
            logging::with_context(
                Level::Debug,
                "lips::metadata",
                "metadata search cache hit",
                serde_json::json!({ "query": chain[0], "results": hit.len() }),
            );
            return hit.into_iter().take(limit).collect();
        }

        let started = Instant::now();
        let futures = enabled.iter().map(|source| {
            let source = *source;
            let chain = &chain;
            async move {
                let results = self.search_one(source, chain, limit).await;
                (source, results)
            }
        });
        let collected = futures_util::future::join_all(futures).await;

        let mut all: Vec<MetadataSuggestion> = Vec::new();
        for (source, results) in collected {
            match results {
                Ok(mut items) => {
                    logging::with_context(
                        Level::Info,
                        "lips::metadata",
                        "metadata provider finished",
                        serde_json::json!({
                            "provider": source,
                            "query": chain[0],
                            "results": items.len(),
                            "elapsedMs": started.elapsed().as_millis() as u64,
                        }),
                    );
                    all.append(&mut items);
                }
                Err(err) => logging::with_context(
                    Level::Warn,
                    "lips::metadata",
                    "metadata provider failed",
                    serde_json::json!({ "provider": source, "query": chain[0], "error": err }),
                ),
            }
        }

        let ranked = rank(&chain[0], all, limit);
        logging::with_context(
            Level::Notice,
            "lips::metadata",
            "metadata search done",
            serde_json::json!({
                "query": chain[0],
                "sources": enabled,
                "results": ranked.len(),
                "elapsedMs": started.elapsed().as_millis() as u64,
            }),
        );
        self.cache_put(cache_key, ranked.clone());
        ranked
    }

    /// Tries the query chain until a provider returns something.
    async fn search_one(
        &self,
        source: &str,
        chain: &[String],
        limit: usize,
    ) -> Result<Vec<MetadataSuggestion>, String> {
        let mut last_error: Option<String> = None;
        for query in chain {
            self.respect_throttle(source).await;
            let attempt = match source {
                "openlibrary" => openlibrary::search(self.client(), query, limit).await,
                "anilist" => anilist::search(self.client(), query, limit).await,
                "webnovel" => webnovel::search(self.client(), query, limit).await,
                other => Err(format!("unknown metadata provider: {other}")),
            };
            match attempt {
                Ok(items) if !items.is_empty() => return Ok(items),
                Ok(_) => continue,
                Err(err) => {
                    // A hard failure (network/parse) is not worth retrying with
                    // another query variant.
                    last_error = Some(err);
                    break;
                }
            }
        }
        match last_error {
            Some(err) => Err(err),
            None => Ok(Vec::new()),
        }
    }
}

/// Scores, dedupes (merging missing fields) and sorts suggestions.
pub fn rank(query: &str, items: Vec<MetadataSuggestion>, limit: usize) -> Vec<MetadataSuggestion> {
    let mut scored: Vec<MetadataSuggestion> = items
        .into_iter()
        .map(|mut item| {
            let similarity = normalize::title_similarity(query, &item.title);
            let cover = if item.cover_url.is_some() { 1.0 } else { 0.0 };
            let author = if item.author.is_some() { 1.0 } else { 0.0 };
            let year = match (item.year, query_year(query)) {
                (Some(y), Some(q)) if y == q => 1.0,
                _ => 0.0,
            };
            item.score = 0.45 * similarity
                + 0.2 * provider_weight(&item.source)
                + 0.15 * cover
                + 0.1 * author
                + 0.1 * year;
            item
        })
        .collect();

    scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));

    let mut out: Vec<MetadataSuggestion> = Vec::with_capacity(scored.len().min(limit));
    for item in scored {
        match out.iter_mut().position(|existing| same_entry(existing, &item)) {
            Some(at) => merge_missing(&mut out[at], item),
            None => out.push(item),
        }
        if out.len() >= limit {
            break;
        }
    }
    out
}

fn query_year(query: &str) -> Option<i64> {
    query
        .split_whitespace()
        .filter_map(|word| {
            let digits: String = word.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() == 4 {
                digits.parse::<i64>().ok()
            } else {
                None
            }
        })
        .find(|year| (1900..=2100).contains(year))
}

fn author_key(author: Option<&str>) -> String {
    author
        .map(normalize::normalize_title)
        .unwrap_or_default()
}

/// Two suggestions describe the same book when their main titles match and
/// their authors are compatible: equal, or at least one side unknown (a
/// source without an author must still merge into one that has it).
fn same_entry(a: &MetadataSuggestion, b: &MetadataSuggestion) -> bool {
    if normalize::base_title(&a.title) != normalize::base_title(&b.title) {
        return false;
    }
    let (ka, kb) = (author_key(a.author.as_deref()), author_key(b.author.as_deref()));
    ka.is_empty() || kb.is_empty() || ka == kb
}

/// Fills empty fields of `target` from `other` (never overwrites).
fn merge_missing(target: &mut MetadataSuggestion, other: MetadataSuggestion) {
    if target.author.is_none() {
        target.author = other.author;
    }
    if target.cover_url.is_none() {
        target.cover_url = other.cover_url;
    }
    if target.description.is_none() {
        target.description = other.description;
    }
    if target.year.is_none() {
        target.year = other.year;
    }
    if target.title_original.is_none() {
        target.title_original = other.title_original;
    }
    if target.language.is_none() {
        target.language = other.language;
    }
    if target.external_url.is_none() {
        target.external_url = other.external_url;
    }
    if target.genres.is_empty() {
        target.genres = other.genres;
    }
}

/// Truncates a description to a sane size for the UI.
pub fn trim_description(text: &str, max: usize) -> String {
    let cleaned = text.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n");
    let cleaned = cleaned.trim().to_string();
    if cleaned.chars().count() <= max {
        return cleaned;
    }
    let mut out: String = cleaned.chars().take(max).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn suggestion(source: &str, title: &str, author: Option<&str>, cover: Option<&str>) -> MetadataSuggestion {
        let mut item = MetadataSuggestion::new(source, "1", title);
        item.author = author.map(|a| a.to_string());
        item.cover_url = cover.map(|c| c.to_string());
        item
    }

    #[test]
    fn ranks_exact_title_first() {
        let items = vec![
            suggestion("webnovel", "Gacha Sovereign", Some("Someone"), None),
            suggestion("anilist", "My Gift Lvl 9999 Unlimited Gacha", Some("Shisui Meikyou"), Some("https://x/cover.jpg")),
            suggestion("openlibrary", "Backstabbed in a Backwater Dungeon", Some("Shisui Meikyou"), None),
        ];
        let ranked = rank("My Gift Lvl 9999 Unlimited Gacha", items, 10);
        assert_eq!(ranked[0].title, "My Gift Lvl 9999 Unlimited Gacha");
        assert!(ranked[0].score > ranked[1].score);
    }

    #[test]
    fn dedupes_and_merges_missing_fields() {
        let items = vec![
            suggestion("anilist", "Backstabbed in a Backwater Dungeon: My Party Tried to Kill Me", None, Some("https://a/cover.jpg")),
            suggestion("openlibrary", "Backstabbed in a Backwater Dungeon", Some("Shisui Meikyou"), None),
        ];
        let ranked = rank("backstabbed in a backwater dungeon", items, 10);
        assert_eq!(ranked.len(), 1, "same base title + no author must merge");
        assert!(ranked[0].cover_url.is_some(), "cover merged from the first");
        assert!(ranked[0].author.is_some(), "author merged from the second");
    }

    #[test]
    fn does_not_merge_different_authors() {
        let items = vec![
            suggestion("openlibrary", "Gacha Gacha", Some("Alpha One"), None),
            suggestion("openlibrary", "Gacha Gacha", Some("Beta Two"), None),
        ];
        let ranked = rank("gacha gacha", items, 10);
        assert_eq!(ranked.len(), 2, "different authors are different books");
    }

    #[test]
    fn respects_limit() {
        let items: Vec<MetadataSuggestion> = (0..10)
            .map(|i| suggestion("openlibrary", &format!("Book {i}"), None, None))
            .collect();
        assert_eq!(rank("book", items, 3).len(), 3);
    }

    #[test]
    fn year_in_query_boosts_matching_year() {
        let mut old = suggestion("openlibrary", "Gacha Gacha", None, None);
        old.year = Some(2006);
        let mut new = suggestion("openlibrary", "Gacha Gacha", None, None);
        new.year = Some(2021);
        let ranked = rank("gacha gacha 2021", vec![old, new], 2);
        assert_eq!(ranked[0].year, Some(2021));
    }

    #[test]
    fn trims_descriptions_and_strips_breaks() {
        assert_eq!(trim_description("A<br>B<br />C", 100), "A\nB\nC");
        let long = "x".repeat(50);
        assert_eq!(trim_description(&long, 10).chars().count(), 11);
    }

    #[test]
    fn extracts_year_from_query() {
        assert_eq!(query_year("gacha 2021"), Some(2021));
        assert_eq!(query_year("lvl 9999"), None);
    }
}
