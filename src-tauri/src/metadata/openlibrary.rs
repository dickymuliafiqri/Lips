//! Open Library provider: `GET /search.json`.
//! Free, keyless, rate limit ~1 request/second (see `/developers/api`).

use serde::Deserialize;

use super::{trim_description, MetadataSuggestion};
use crate::logging::{self, Level};

const BASE: &str = "https://openlibrary.org";

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    docs: Vec<Doc>,
}

#[derive(Debug, Deserialize)]
struct Doc {
    key: Option<String>,
    title: Option<String>,
    #[serde(default)]
    author_name: Vec<String>,
    cover_i: Option<i64>,
    first_publish_year: Option<i64>,
    #[serde(default)]
    language: Vec<String>,
    #[serde(default)]
    subject: Vec<String>,
    first_sentence: Option<Vec<String>>,
}

pub async fn search(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<MetadataSuggestion>, String> {
    let url = format!("{BASE}/search.json");
    let fields = "key,title,author_name,cover_i,first_publish_year,language,subject,first_sentence";
    let limit_str = limit.to_string();
    let response = client
        .get(&url)
        .query(&[("q", query), ("limit", limit_str.as_str()), ("fields", fields)])
        .send()
        .await
        .map_err(|e| format!("openlibrary request: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("openlibrary HTTP {}", response.status()));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("openlibrary body: {e}"))?;
    parse(&body)
}

/// Parses a `/search.json` payload (kept separate for fixture tests).
pub fn parse(body: &str) -> Result<Vec<MetadataSuggestion>, String> {
    let parsed: SearchResponse =
        serde_json::from_str(body).map_err(|e| format!("openlibrary parse: {e}"))?;
    let mut out = Vec::with_capacity(parsed.docs.len());
    for doc in parsed.docs {
        let Some(title) = doc.title.filter(|t| !t.trim().is_empty()) else {
            continue;
        };
        let key = doc.key.unwrap_or_else(|| title.clone());
        let external_id = key.trim_start_matches("/works/").to_string();
        let mut item = MetadataSuggestion::new("openlibrary", &external_id, title);
        item.author = if doc.author_name.is_empty() {
            None
        } else {
            Some(doc.author_name.join(", "))
        };
        item.year = doc.first_publish_year;
        item.cover_url = doc
            .cover_i
            .map(|id| format!("https://covers.openlibrary.org/b/id/{id}-L.jpg"));
        item.external_url = Some(format!("{BASE}{key}"));
        item.language = doc.language.first().map(|code| iso_language(code));
        item.genres = doc.subject.into_iter().take(8).collect();
        item.description = doc
            .first_sentence
            .and_then(|sentences| sentences.into_iter().next())
            .map(|s| trim_description(&s, 2000));
        out.push(item);
    }
    logging::with_context(
        Level::Debug,
        "lips::metadata",
        "openlibrary parsed",
        serde_json::json!({ "results": out.len() }),
    );
    Ok(out)
}

/// Open Library uses MARC-ish codes ("eng", "ind"); map the common ones.
fn iso_language(code: &str) -> String {
    match code {
        "eng" => "en",
        "ind" => "id",
        "jpn" => "ja",
        "kor" => "ko",
        "chi" | "zho" => "zh",
        "spa" => "es",
        "fre" | "fra" => "fr",
        other => other,
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "numFound": 1,
      "docs": [
        {
          "key": "/works/OL28158667W",
          "title": "Backstabbed in a Backwater Dungeon",
          "author_name": ["Shisui Meikyou", "Takashi Ohmae", "tef"],
          "cover_i": 14778743,
          "first_publish_year": 2022,
          "language": ["eng"],
          "subject": ["Fantasy", "Adventure"],
          "first_sentence": ["A kid named Light is the only human member."]
        }
      ]
    }"#;

    #[test]
    fn parses_search_document() {
        let items = parse(FIXTURE).unwrap();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.source, "openlibrary");
        assert_eq!(item.id, "openlibrary:OL28158667W");
        assert_eq!(item.author.as_deref(), Some("Shisui Meikyou, Takashi Ohmae, tef"));
        assert_eq!(item.year, Some(2022));
        assert_eq!(
            item.cover_url.as_deref(),
            Some("https://covers.openlibrary.org/b/id/14778743-L.jpg")
        );
        assert_eq!(item.language.as_deref(), Some("en"));
        assert_eq!(item.genres, vec!["Fantasy", "Adventure"]);
        assert_eq!(item.external_url.as_deref(), Some("https://openlibrary.org/works/OL28158667W"));
        assert!(item.description.as_deref().unwrap().starts_with("A kid named Light"));
    }

    #[test]
    fn skips_documents_without_title() {
        let body = r#"{ "docs": [ { "key": "/works/OL1W" }, { "title": " " } ] }"#;
        assert!(parse(body).unwrap().is_empty());
    }

    #[test]
    fn handles_missing_optional_fields() {
        let body = r#"{ "docs": [ { "key": "/works/OL2W", "title": "Solo" } ] }"#;
        let items = parse(body).unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].author.is_none());
        assert!(items[0].cover_url.is_none());
        assert!(items[0].genres.is_empty());
    }

    #[test]
    fn maps_languages() {
        assert_eq!(iso_language("eng"), "en");
        assert_eq!(iso_language("ind"), "id");
        assert_eq!(iso_language("xyz"), "xyz");
    }
}
