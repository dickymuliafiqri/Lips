# Metadata search for novels

Status: plan (not implemented)
Goal: when adding/editing a novel, typing part of a title shows suggestions; picking one
fills cover, author and the other available metadata automatically.

## 1. Scope

In:
- Debounced suggestion search in the "Add novel" and "Edit novel" dialogs.
- Auto-fill: title, author, cover, description, genres/tags, year, language, source link.
- Cover download into app storage and display on library/book cards.
- Settings: optional Google Books API key, per-source toggles.
- Structured logging of every lookup (`lips::metadata`).

Out:
- Chapter text import (already exists).
- Tracking/updating metadata after creation (a "Refresh metadata" button is a later nicety).
- Scraping NovelUpdates (no public API, staff asks not to scrape, anti-scraping in place).
- Sources requiring a paid plan (ISBNdb) or per-user tokens (Hardcover) by default.

## 2. Sources (verified live on 2026-12-27)

| id | Source | Endpoint | Key | Metadata | Priority |
|----|--------|----------|-----|----------|----------|
| `openlibrary` | Open Library | `GET https://openlibrary.org/search.json?q={q}&limit=10&fields=key,title,author_name,cover_i,first_publish_year,language,subject` | none | title, authors, year, cover id, subjects; editions via `/works/{id}/editions.json` | 1 (books) |
| `anilist` | AniList | `POST https://graphql.anilist.co` (`Page.media(search, type: MANGA)`) | none | romaji/english/native titles, cover, description, staff (author/illustrator), genres, year, status, volumes | 1 (light/web novel) |
| `webnovel` | WebNovel (Qidian) | `GET https://webnovel.com/go/pcm/search/result?keywords={q}&pageIndex=1&pageSize=10` | none | bookName, authorName, description, tagInfo, totalScore; cover `https://book-pic.webnovel.com/bookcover/{bookId}?imageMogr2/thumbnail/300x` | 2 (webnovel) |
| `googlebooks` | Google Books | `GET https://www.googleapis.com/books/v1/volumes?q=intitle:{q}&maxResults=10&key={key}` | **required** (keyless = HTTP 429) | title, authors, publishedDate, description, categories, imageLinks.thumbnail | 3 (only when key set) |

Not included by default: Hardcover (account token, but has Web Novel/Light Novel categories),
ISBNdb (paid), Big Book API (50 req/day, English only), Jikan/MAL (rate limits, unverified here),
NovelUpdates (no API).

Attribution: each suggestion carries its source; the dialog footer links to the source sites
(Open Library asks for a courtesy link).

## 3. Backend design (Rust)

New module `src-tauri/src/metadata/`:

```
metadata/
  mod.rs          // MetadataProvider trait, MetadataSuggestion, aggregator, ranking, cache
  normalize.rs    // query normalization + fallback query chain
  openlibrary.rs
  anilist.rs
  webnovel.rs
  googlebooks.rs
  cover.rs        // cover download/validation
  tests.rs        // fixture-based tests (no network)
```

```rust
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataSuggestion {
    pub id: String,            // "{source}:{externalId}"
    pub source: String,        // openlibrary | anilist | webnovel | googlebooks
    pub title: String,
    pub title_original: Option<String>, // kanji / romaji when available
    pub author: Option<String>,
    pub year: Option<i64>,
    pub cover_url: Option<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub language: Option<String>,
    pub external_url: Option<String>,
    pub score: f64,            // ranking score, highest first
}

use std::future::Future;
use std::pin::Pin;

pub type ProviderFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<MetadataSuggestion>, String>> + Send + 'a>>;

pub trait MetadataProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn requires_key(&self) -> bool { false }
    fn search<'a>(
        &'a self,
        client: &'a reqwest::Client,
        query: &'a str,
        limit: usize,
    ) -> ProviderFuture<'a>;
}
```

Aggregator (`metadata_search` command):
1. Normalize query: trim, collapse whitespace, strip surrounding quotes.
2. Build the fallback chain (max 3): full query → part before `:` / ` - ` / `(` → first 6 words.
   For each provider, try chain entries until it returns >= 1 result (`mugen gacha` and kanji
   proved useless on Open Library, so only the raw query and its English prefix are tried).
3. Run enabled providers in parallel (`futures_util::future::join_all` over boxed futures),
   each with an 8 s timeout and its own error isolation (one failing source never fails the call).
4. Throttle per provider (min interval guarded by a `Mutex<HashMap<&str, Instant>>`):
   openlibrary 1000 ms, anilist 1500 ms, webnovel 1500 ms, googlebooks 500 ms.
5. Dedupe: key = normalized(title) without subtitle + first author surname. Keep the entry with
   the best score, but merge missing fields from duplicates (e.g. AniList cover + OL author).
6. Rank:
   `score = 0.45*title_similarity + 0.2*provider_weight + 0.15*has_cover + 0.1*has_author + 0.1*year_bonus`
   - title_similarity: 1.0 exact (normalized), 0.8 prefix, else token Jaccard.
   - provider_weight: anilist/openlibrary 1.0, webnovel 0.8, googlebooks 0.9.
   - year_bonus: 1.0 when the query contains that year.
7. Cap at 15 results, log counts + durations per provider.

Caching: in-memory `Mutex<HashMap<String, (Instant, Vec<MetadataSuggestion>)>>`, TTL 10 min,
keyed by normalized query + source set. No persistent cache (results are cheap to refetch).

### Commands (`src-tauri/src/metadata_commands.rs`)

```rust
metadata_search(query: String, limit: Option<u32>, sources: Option<Vec<String>>)
    -> Vec<MetadataSuggestion>
download_cover(url: String) -> CoverResult { path: String, bytes: u64, content_type: String }
metadata_sources() -> Vec<SourceInfo> { id, name, requiresKey, enabled, docsUrl }
```

`download_cover`:
- HTTPS only, host allow-list (`openlibrary.org`, `covers.openlibrary.org`, `anilist.co`,
  `s4.anilist.co`, `webnovel.com`, `book-pic.webnovel.com`, `books.google.com`,
  `books.googleusercontent.com`).
- 10 s timeout, max 5 MB, `content-type` must start with `image/`.
- Saved to `app_data_dir/covers/<sha256(url)[..16]>.<jpg|png|webp>` (the asset protocol scope
  already allows the data dir, so `convertFileSrc` can display it).

### Data model (migration v8)

```sql
ALTER TABLE books ADD COLUMN description TEXT;
ALTER TABLE books ADD COLUMN genres TEXT;          -- JSON array
ALTER TABLE books ADD COLUMN metadata_source TEXT;
ALTER TABLE books ADD COLUMN metadata_id TEXT;
```

`create_book` / `update_book` gain optional `coverPath`, `description`, `genres`,
`metadataSource`, `metadataId`. `Book` struct + `src/lib/types.ts` are extended accordingly.

## 4. Frontend design

- `src/stores/metadata.ts` (Pinia): `query`, `results`, `loading`, `error`, `selected`,
  `sources`; `search(query)` with 400 ms debounce and a request sequence number so stale
  responses are dropped; `select(suggestion)`, `reset()`.
- `src/components/library/MetadataSearch.vue`: text input + suggestion list
  (cover thumb 40x56, title, author · year, source badge), keyboard navigation
  (↑/↓/Enter/Esc), loading spinner, "no matches" state, footer with source links.
- `LibraryView.vue`:
  - Add/Edit dialog: `MetadataSearch` above the title field. Selecting fills the form and
    previews the cover; a "Remove" button clears the selection.
  - On save (create): `create_book(...)` then `download_cover(url)` then `update_book` with the
    cover path; on edit: same update path.
  - Book cards show the cover (`convertFileSrc(coverPath)`) with the current gradient + initial
    as fallback.
- `SettingsView.vue`: "Metadata" section: Google Books API key input (stored via `set_setting`,
  key `google_books_api_key`), per-source toggles (localStorage), note on rate limits and that
  all requests go through the app, never a browser.

## 5. Robustness rules

- Every provider call: timeout, error isolation, throttle, identifying User-Agent
  (`Lips/0.1 (audiobook metadata)`).
- Endpoints are unofficial where noted (WebNovel JSON, AniList GraphQL is official): a broken
  source degrades to "no results from this source", never a dialog error.
- No network in tests: fixtures only.
- Covers are downloaded, never hotlinked in the UI (offline library).
- Query length capped (200 chars), results capped, descriptions truncated to 2000 chars.
- Log to `lips::metadata`: query, provider, status, results, durationMs; cover downloads log
  host, bytes, content type (never full URLs with tokens).

## 6. Tests

Rust (`cargo test`, fixture JSON, no network):
- Open Library search parse + cover id extraction.
- AniList GraphQL parse (english/native titles, staff roles → author/illustrator).
- WebNovel search parse (bookName/authorName/tagInfo/cover url).
- Google Books parse (thumbnail http→https).
- `normalize`: punctuation, unicode, subtitle stripping, fallback chain.
- Ranking: exact title beats prefix beats partial; dedupe merges fields.
- `download_cover`: rejects non-image content type, oversized body, non-allowed host
  (unit-tested with a local fixture server or by feeding bytes to the validator).

Frontend: `pnpm build` (vue-tsc) must pass.

Manual acceptance on device (user):
1. Add novel → type `My Gift Lvl 9999` → the Gacha LN appears → select → title/author/cover filled.
2. Save → library card shows the cover, book page shows author.
3. Type `gacha 9999` → at least one plausible suggestion or a clean "no matches".
4. Airplane mode → suggestions show an error, manual entry still works.
5. Logs page shows `lips::metadata` entries with provider counts.

## 7. Milestones

- M1 (backend core): providers, normalize, ranking, `metadata_search`, fixtures, logs.
- M2 (persistence): migration v8, book fields, `download_cover`, `metadata_sources`.
- M3 (UI): store, `MetadataSearch`, dialog integration, cover display.
- M4 (settings + polish): API key field, toggles, attribution, error states.

Each milestone ends with `pnpm build`, commit and a CI APK; the user validates on device.

## 8. Risks and mitigations

| Risk | Mitigation |
|------|------------|
| WebNovel JSON endpoint changes | Isolated provider, feature toggle, logged failures |
| Rate limits / blocks | Throttle, cache, identifying UA, low volume (user-initiated) |
| Cover hotlink / offline | Download into app storage, show local path |
| Source returns unrelated titles (`gacha 9999` → 721 loose matches) | Ranking by title similarity, show source badge |
| Indonesian titles not found | Fallback chain, manual entry always available, AniList synonyms |
| Google Books key missing | Source disabled, UI explains why |
| Covers too large | 5 MB cap, content-type check |
| Copyrights of covers | Store locally for personal use only; README note |
