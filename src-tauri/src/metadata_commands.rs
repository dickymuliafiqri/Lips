//! Metadata search commands used by the "Add novel" dialog.
//!
//! Requests run in Rust so they are not subject to WebView CORS and keep
//! working while the app is backgrounded. Results are ranked and cached by
//! [`crate::metadata::MetadataSearch`].

use std::path::PathBuf;

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{Manager, State};

use crate::logging::{self, Level};
use crate::metadata::{MetadataSearch, MetadataSuggestion, SourceInfo};

type CmdResult<T> = Result<T, String>;

/// Max cover size accepted from a provider (bytes).
const MAX_COVER_BYTES: u64 = 5 * 1024 * 1024;

/// Hosts a cover URL may point to. Anything else is rejected so the command
/// cannot be used as a generic file downloader.
const COVER_HOSTS: &[&str] = &[
    "openlibrary.org",
    "covers.openlibrary.org",
    "anilist.co",
    "s4.anilist.co",
    "webnovel.com",
    "book-pic.webnovel.com",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverResult {
    /// Absolute path of the saved image (inside the app data dir).
    pub path: String,
    /// Path relative to the app data dir, as stored in `books.cover_path`.
    pub relative_path: String,
    pub bytes: u64,
    pub content_type: String,
}

/// Searches the enabled metadata providers for a title.
#[tauri::command]
pub async fn metadata_search(
    searcher: State<'_, std::sync::Arc<MetadataSearch>>,
    query: String,
    limit: Option<u32>,
    sources: Option<Vec<String>>,
) -> CmdResult<Vec<MetadataSuggestion>> {
    let limit = limit.unwrap_or(15) as usize;
    Ok(searcher.search(&query, limit, sources).await)
}

/// Lists the available providers for the settings UI.
#[tauri::command]
pub async fn metadata_sources() -> CmdResult<Vec<SourceInfo>> {
    Ok(crate::metadata::SOURCES.to_vec())
}

fn host_allowed(url: &reqwest::Url) -> bool {
    match url.host_str() {
        Some(host) => COVER_HOSTS
            .iter()
            .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}"))),
        None => false,
    }
}

/// Downloads a cover image into `<app_data_dir>/covers/` and returns its path.
/// Only https URLs on known cover hosts are accepted, images only, max 5 MB.
#[tauri::command]
pub async fn download_cover(
    app: tauri::AppHandle,
    url: String,
) -> CmdResult<CoverResult> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| format!("invalid cover url: {e}"))?;
    if parsed.scheme() != "https" {
        return Err("cover url must use https".into());
    }
    if !host_allowed(&parsed) {
        return Err(format!(
            "cover host not allowed: {}",
            parsed.host_str().unwrap_or("?")
        ));
    }

    let client = reqwest::Client::builder()
        .user_agent("Lips/0.1 (audiobook cover download)")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| format!("http client: {e}"))?;
    let response = client
        .get(parsed.clone())
        .send()
        .await
        .map_err(|e| format!("cover request: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("cover HTTP {}", response.status()));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !content_type.starts_with("image/") {
        return Err(format!("not an image: {content_type}"));
    }
    if response.content_length().unwrap_or(0) > MAX_COVER_BYTES {
        return Err("cover too large".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("cover body: {e}"))?;
    if bytes.len() as u64 > MAX_COVER_BYTES {
        return Err("cover too large".into());
    }

    let extension = match content_type.as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        _ => "jpg",
    };
    let hash = Sha256::digest(parsed.as_str().as_bytes());
    let hex: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    let name = format!("{hex}.{extension}");
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("app data dir: {e}"))?;
    let dir: PathBuf = data_dir.join("covers");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let path = dir.join(&name);
    std::fs::write(&path, &bytes).map_err(|e| format!("write {}: {e}", path.display()))?;

    let relative_path = format!("covers/{name}");
    logging::with_context(
        Level::Info,
        "lips::metadata",
        "cover downloaded",
        serde_json::json!({
            "host": parsed.host_str(),
            "bytes": bytes.len(),
            "contentType": content_type,
            "relativePath": relative_path,
        }),
    );
    Ok(CoverResult {
        path: path.to_string_lossy().to_string(),
        relative_path,
        bytes: bytes.len() as u64,
        content_type,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(raw: &str) -> reqwest::Url {
        reqwest::Url::parse(raw).unwrap()
    }

    #[test]
    fn allows_known_cover_hosts() {
        assert!(host_allowed(&url("https://covers.openlibrary.org/b/id/1-L.jpg")));
        assert!(host_allowed(&url("https://s4.anilist.co/file/x.jpg")));
        assert!(host_allowed(&url("https://book-pic.webnovel.com/bookcover/1")));
    }

    #[test]
    fn rejects_other_hosts() {
        assert!(!host_allowed(&url("https://evil.example.com/x.jpg")));
        assert!(!host_allowed(&url("https://s4.anilist.co.evil.com/x.jpg")));
        assert!(!host_allowed(&url("https://openlibrary.org.evil.com/x.jpg")));
    }
}
