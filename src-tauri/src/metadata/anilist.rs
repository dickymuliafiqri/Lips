//! AniList provider: GraphQL `POST https://graphql.anilist.co`.
//! Free without a key, ~90 requests/minute. Light novels live under
//! `type: MANGA` with `format: NOVEL`; this is the only source that returns
//! the original Japanese (kanji) and romaji titles.

use serde::Deserialize;

use super::{trim_description, MetadataSuggestion};
use crate::logging::{self, Level};

const ENDPOINT: &str = "https://graphql.anilist.co";

const QUERY: &str = r#"
query ($search: String, $perPage: Int) {
  Page(perPage: $perPage) {
    media(search: $search, type: MANGA, sort: SEARCH_MATCH) {
      id
      format
      status
      genres
      averageScore
      startDate { year }
      synonyms
      siteUrl
      title { romaji english native }
      coverImage { extraLarge large }
      description(asHtml: false)
      staff(perPage: 6) { edges { role node { name { full } } } }
    }
  }
}"#;

/// Everything needed from the GraphQL envelope.
#[derive(Debug, Deserialize)]
pub struct GraphQlResponse {
    pub data: Option<MediaData>,
    #[serde(default)]
    pub errors: Vec<GraphQlError>,
}

#[derive(Debug, Deserialize)]
pub struct GraphQlError {
    pub message: String,
}

#[derive(Debug, Deserialize)]
pub struct MediaData {
    #[serde(rename = "Page")]
    pub page: MediaPage,
}

#[derive(Debug, Deserialize)]
pub struct MediaPage {
    #[serde(default)]
    pub media: Vec<Media>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub id: i64,
    pub format: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    pub average_score: Option<i64>,
    pub start_date: Option<FuzzyDate>,
    #[serde(default)]
    pub synonyms: Vec<String>,
    pub site_url: Option<String>,
    pub title: Titles,
    pub cover_image: Option<Cover>,
    pub description: Option<String>,
    #[serde(default)]
    pub staff: Staff,
}

#[derive(Debug, Deserialize)]
pub struct Titles {
    pub romaji: Option<String>,
    pub english: Option<String>,
    pub native: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Cover {
    #[serde(rename = "extraLarge")]
    pub extra_large: Option<String>,
    pub large: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FuzzyDate {
    pub year: Option<i64>,
}

#[derive(Debug, Deserialize, Default)]
pub struct Staff {
    #[serde(default)]
    pub edges: Vec<StaffEdge>,
}

#[derive(Debug, Deserialize)]
pub struct StaffEdge {
    pub role: Option<String>,
    pub node: StaffNode,
}

#[derive(Debug, Deserialize)]
pub struct StaffNode {
    pub name: StaffName,
}

#[derive(Debug, Deserialize)]
pub struct StaffName {
    pub full: Option<String>,
}

pub async fn search(
    client: &reqwest::Client,
    query: &str,
    limit: usize,
) -> Result<Vec<MetadataSuggestion>, String> {
    let payload = serde_json::json!({
        "query": QUERY,
        "variables": { "search": query, "perPage": limit.min(10) },
    });
    let response = client
        .post(ENDPOINT)
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .body(payload.to_string())
        .send()
        .await
        .map_err(|e| format!("anilist request: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("anilist HTTP {}", response.status()));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("anilist body: {e}"))?;
    parse(&body)
}

/// Parses a GraphQL response body (fixture-testable).
pub fn parse(body: &str) -> Result<Vec<MetadataSuggestion>, String> {
    let parsed: GraphQlResponse =
        serde_json::from_str(body).map_err(|e| format!("anilist parse: {e}"))?;
    if let Some(first) = parsed.errors.first() {
        return Err(format!("anilist error: {}", first.message));
    }
    let Some(data) = parsed.data else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(data.page.media.len());
    for media in data.page.media {
        let english = media.title.english.clone().filter(|t| !t.trim().is_empty());
        let romaji = media.title.romaji.clone().filter(|t| !t.trim().is_empty());
        let native = media.title.native.clone().filter(|t| !t.trim().is_empty());
        let title = english
            .clone()
            .or_else(|| romaji.clone())
            .or_else(|| native.clone())
            .unwrap_or_else(|| format!("AniList {}", media.id));
        let mut item = MetadataSuggestion::new("anilist", &media.id.to_string(), title);
        // Prefer the Japanese title as the "original" one.
        item.title_original = native.or(romaji);
        item.author = staff_in_role(&media.staff, &["Story", "Original Story", "Story & Art"]);
        item.year = media.start_date.and_then(|date| date.year);
        item.cover_url = media
            .cover_image
            .and_then(|cover| cover.extra_large.or(cover.large));
        item.description = media.description.map(|d| trim_description(&d, 2000));
        item.genres = media.genres;
        item.external_url = media.site_url;
        out.push(item);
    }
    logging::with_context(
        Level::Debug,
        "lips::metadata",
        "anilist parsed",
        serde_json::json!({ "results": out.len() }),
    );
    Ok(out)
}

fn staff_in_role(staff: &Staff, roles: &[&str]) -> Option<String> {
    let names: Vec<String> = staff
        .edges
        .iter()
        .filter(|edge| {
            edge.role
                .as_deref()
                .map(|role| roles.iter().any(|wanted| role.starts_with(wanted)))
                .unwrap_or(false)
        })
        .filter_map(|edge| edge.node.name.full.clone())
        .collect();
    if names.is_empty() {
        None
    } else {
        Some(names.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{
      "data": {
        "Page": {
          "media": [
            {
              "id": 137514,
              "format": "NOVEL",
              "status": "RELEASING",
              "genres": ["Action", "Adventure", "Fantasy"],
              "averageScore": 68,
              "startDate": { "year": 2021 },
              "synonyms": ["My Gift LVL 9999 Unlimited Gacha"],
              "siteUrl": "https://anilist.co/manga/137514",
              "title": {
                "romaji": "Shinjiteita Nakamatachi ni Dungeon Okuchi de Korosarekaketa ga Gift \"Mugen Gacha\" de Level 9999 no Nakamatachi wo Te ni Irete Moto Party Member to Sekai ni Fukushuu & \"Zamaa!\" Shimasu!",
                "english": "Backstabbed in a Backwater Dungeon: My Trusted Companions Tried to Kill Me",
                "native": "信じていた仲間達にダンジョン奥地で殺されかけたがギフト『無限ガチャ』でレベル9999の仲間達を手に入れて元パーティーメンバーと世界に復讐＆『ざまぁ!』します!"
              },
              "coverImage": {
                "extraLarge": "https://s4.anilist.co/file/anilistcdn/media/manga/cover/large/bx137514-jvMLgaxV2lGW.jpg",
                "large": "https://s4.anilist.co/file/anilistcdn/media/manga/cover/medium/bx137514-jvMLgaxV2lGW.jpg"
              },
              "description": "A kid named Light is the only human member.<br><br>(Source: Seven Seas Entertainment)",
              "staff": {
                "edges": [
                  { "role": "Story", "node": { "name": { "full": "Shisui Meikyou" } } },
                  { "role": "Illustration", "node": { "name": { "full": "tef" } } },
                  { "role": "Translator (English)", "node": { "name": { "full": "Gad Onyeneho" } } }
                ]
              }
            }
          ]
        }
      }
    }"#;

    #[test]
    fn parses_media_with_titles_and_staff() {
        let items = parse(FIXTURE).unwrap();
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.id, "anilist:137514");
        assert_eq!(
            item.title,
            "Backstabbed in a Backwater Dungeon: My Trusted Companions Tried to Kill Me"
        );
        assert!(item.title_original.as_deref().unwrap().starts_with("信じていた仲間達"));
        assert_eq!(item.author.as_deref(), Some("Shisui Meikyou"), "only story roles, not translator/illustrator");
        assert_eq!(item.year, Some(2021));
        assert_eq!(
            item.cover_url.as_deref(),
            Some("https://s4.anilist.co/file/anilistcdn/media/manga/cover/large/bx137514-jvMLgaxV2lGW.jpg")
        );
        assert_eq!(item.genres, vec!["Action", "Adventure", "Fantasy"]);
        assert!(!item.description.as_deref().unwrap().contains("<br>"));
    }

    #[test]
    fn romanji_is_title_when_english_missing() {
        let body = r#"{"data":{"Page":{"media":[{"id":1,"title":{"romaji":"Romaji Only","english":null,"native":"日本語"},"coverImage":null,"staff":{"edges":[]}}]}}}"#;
        let items = parse(body).unwrap();
        assert_eq!(items[0].title, "Romaji Only");
        assert_eq!(items[0].title_original.as_deref(), Some("日本語"));
    }

    #[test]
    fn graphql_errors_are_reported() {
        let body = r#"{"data":null,"errors":[{"message":"Too Many Requests"}]}"#;
        let err = parse(body).unwrap_err();
        assert!(err.contains("Too Many Requests"), "{err}");
    }

    #[test]
    fn empty_page_is_ok() {
        assert!(parse(r#"{"data":{"Page":{"media":[]}}}"#).unwrap().is_empty());
    }
}
