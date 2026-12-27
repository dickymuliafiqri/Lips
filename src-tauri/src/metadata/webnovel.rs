//! WebNovel (Qidian) provider: the site's own JSON search endpoint.
//! Undocumented but stable and keyless; failures degrade to "no results".

use serde::Deserialize;

use super::{trim_description, MetadataSuggestion};
use crate::logging::{self, Level};

const ENDPOINT: &str = "https://webnovel.com/go/pcm/search/result";
const COVER_BASE: &str = "https://book-pic.webnovel.com/bookcover";
const BOOK_BASE: &str = "https://www.webnovel.com/book";

#[derive(Debug, Deserialize)]
struct SearchResponse {
    code: Option<i64>,
    data: Option<SearchData>,
}

#[derive(Debug, Deserialize)]
struct SearchData {
    #[serde(rename = "bookInfo")]
    book_info: Option<BookInfo>,
}

#[derive(Debug, Deserialize)]
struct BookInfo {
    #[serde(default)]
    #[serde(rename = "bookItems")]
    book_items: Vec<BookItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookItem {
    book_id: Option<String>,
    book_name: Option<String>,
    author_name: Option<String>,
    description: Option<String>,
    total_score: Option<f64>,
    #[serde(default)]
    tag_info: Vec<TagInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TagInfo {
    tag_name: Option<String>,
}

pub async fn search(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<MetadataSuggestion>, String> {
    let response = client
        .get(ENDPOINT)
        .query(&[
            ("keywords", query),
            ("pageIndex", "1"),
            ("pageSize", &limit.min(20).to_string()),
        ])
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("webnovel request: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("webnovel HTTP {}", response.status()));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("webnovel body: {e}"))?;
    parse(&body)
}

/// Parses a search payload (fixture-testable).
pub fn parse(body: &str) -> Result<Vec<MetadataSuggestion>, String> {
    let parsed: SearchResponse =
        serde_json::from_str(body).map_err(|e| format!("webnovel parse: {e}"))?;
    if let Some(code) = parsed.code {
        if code != 0 {
            return Err(format!("webnovel error code {code}"));
        }
    }
    let items = parsed
        .data
        .and_then(|data| data.book_info)
        .map(|info| info.book_items)
        .unwrap_or_default();

    let mut out = Vec::with_capacity(items.len());
    for book in items {
        let Some(title) = book.book_name.filter(|t| !t.trim().is_empty()) else {
            continue;
        };
        let Some(book_id) = book.book_id else { continue };
        let mut item = MetadataSuggestion::new("webnovel", &book_id, title);
        item.author = book.author_name.filter(|a| !a.trim().is_empty());
        item.description = book.description.map(|d| trim_description(&d, 2000));
        item.cover_url = Some(format!("{COVER_BASE}/{book_id}?imageMogr2/thumbnail/300x"));
        item.external_url = Some(format!("{BOOK_BASE}/{book_id}"));
        item.genres = book
            .tag_info
            .into_iter()
            .filter_map(|tag| tag.tag_name)
            .take(8)
            .collect();
        item.language = Some("en".to_string());
        // totalScore is a 0..5 rating: keep it visible as a genre-like hint
        // only when present, so the UI can show it without a new field.
        if let Some(score) = book.total_score {
            if score > 0.0 {
                item.genres.push(format!("★ {score:.2}"));
            }
        }
        out.push(item);
    }
    logging::with_context(
        Level::Debug,
        "lips::metadata",
        "webnovel parsed",
        serde_json::json!({ "results": out.len() }),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "code": 0,
      "data": {
        "bookInfo": {
          "total": 721,
          "isLast": 0,
          "bookItems": [
            {
              "bookId": "14876435605921105",
              "bookName": "Gacha Sovereign",
              "authorName": "BlueObserver",
              "description": "Alexander Sirius' life has hit rock bottom.",
              "totalScore": 4.63,
              "tagInfo": [
                { "tagName": "FANTASY" },
                { "tagName": "REBIRTH" }
              ]
            }
          ]
        }
      },
      "msg": "Success"
    }"#;

    #[test]
    fn parses_book_items() {
        let items = parse(FIXTURE).unwrap();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.id, "webnovel:14876435605921105");
        assert_eq!(item.title, "Gacha Sovereign");
        assert_eq!(item.author.as_deref(), Some("BlueObserver"));
        assert_eq!(
            item.cover_url.as_deref(),
            Some("https://book-pic.webnovel.com/bookcover/14876435605921105?imageMogr2/thumbnail/300x")
        );
        assert_eq!(item.external_url.as_deref(), Some("https://www.webnovel.com/book/14876435605921105"));
        assert_eq!(item.genres[0], "FANTASY");
        assert!(item.genres.last().unwrap().starts_with("★ 4.63"));
    }

    #[test]
    fn non_zero_code_is_an_error() {
        let err = parse(r#"{"code":1001,"msg":"bad"}"#).unwrap_err();
        assert!(err.contains("1001"), "{err}");
    }

    #[test]
    fn empty_payload_is_ok() {
        assert!(parse(r#"{"code":0,"data":{"bookInfo":{"bookItems":[]}}}"#).unwrap().is_empty());
        assert!(parse(r#"{"code":0}"#).unwrap().is_empty());
    }

    #[test]
    fn skips_items_without_id_or_title() {
        let body = r#"{"code":0,"data":{"bookInfo":{"bookItems":[
            {"bookName":"No Id"},
            {"bookId":"1","bookName":"  "}
        ]}}}"#;
        assert!(parse(body).unwrap().is_empty());
    }
}
