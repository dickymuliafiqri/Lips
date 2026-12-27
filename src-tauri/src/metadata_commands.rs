//! Metadata search commands used by the "Add novel" dialog.
//!
//! Requests run in Rust so they are not subject to WebView CORS and keep
//! working while the app is backgrounded. Results are ranked and cached by
//! [`crate::metadata::MetadataSearch`].

use tauri::State;

use crate::metadata::{MetadataSearch, MetadataSuggestion, SourceInfo};

type CmdResult<T> = Result<T, String>;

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
