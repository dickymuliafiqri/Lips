//! In-app update check and APK download (see `docs/auto-update.md`).
//!
//! Releases are published by CI on version tags (`v<version>`), one APK per
//! release named `Lips-arm64-v<version>.apk` plus `SHA256SUMS.txt`. This module
//! asks the GitHub API for the latest release, compares the version with the
//! running app and streams the APK to disk. Installing it is the native
//! Android side's job (M2).

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::logging::{self, Level};

pub const REPO: &str = "dickymuliafiqri/Lips";
const API_LATEST: &str = "https://api.github.com/repos/dickymuliafiqri/Lips/releases/latest";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Event emitted while an APK downloads.
pub const DOWNLOAD_EVENT: &str = "update-download-progress";
const MAX_APK_BYTES: u64 = 300 * 1024 * 1024;

/// Result of a check, as returned to the frontend.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub title: String,
    pub notes: String,
    pub published_at: String,
    pub release_url: String,
    pub apk_name: String,
    pub apk_url: String,
    pub apk_size: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub downloaded: u64,
    pub total: u64,
}

// ---------------------------------------------------------------------------
// Release parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    #[serde(default)]
    size: u64,
    browser_download_url: String,
}

/// The APK asset of a release: `Lips-arm64-v*.apk`, falling back to the old
/// CI names (`app-arm64-v*-release.apk`) and finally any `.apk`.
fn pick_apk(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    let by_new = assets.iter().find(|a| {
        a.name.starts_with("Lips-arm64-v") && a.name.ends_with(".apk")
    });
    by_new
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.starts_with("app-arm64-v") && a.name.ends_with("-release.apk"))
        })
        .or_else(|| assets.iter().find(|a| a.name.ends_with(".apk")))
}

fn find_asset<'a>(assets: &'a [GithubAsset], name: &str) -> Option<&'a GithubAsset> {
    assets.iter().find(|a| a.name == name)
}

/// "v0.1.2" / "0.1.2" -> [0, 1, 2]; pre-release suffixes are dropped.
pub fn parse_version(text: &str) -> Vec<u64> {
    let cleaned = text.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next().unwrap_or(cleaned);
    core.split('.')
        .map(|part| {
            part.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u64>()
                .unwrap_or(0)
        })
        .collect()
}

/// Numeric comparison: returns true when `latest` is newer than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let mut a = parse_version(latest);
    let mut b = parse_version(current);
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a > b
}

/// Parses a `SHA256SUMS.txt` body ("<hex>  <name>" lines) for one asset.
pub fn sha256_from_sums(body: &str, asset_name: &str) -> Option<String> {
    for line in body.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        // sha256sum prefixes binary-mode lines with '*'.
        let name = parts.next()?.trim_start_matches('*');
        if name == asset_name && hash.len() == 64 {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Builds `UpdateInfo` from a raw GitHub release JSON body. `sha256` comes
/// from the release's `SHA256SUMS.txt` when the caller fetched it.
pub fn parse_release(
    body: &str,
    current_version: &str,
    sha256: Option<String>,
) -> Result<UpdateInfo, String> {
    let release: GithubRelease =
        serde_json::from_str(body).map_err(|e| format!("parse release: {e}"))?;
    if release.tag_name.trim().is_empty() {
        return Err("release has no tag".into());
    }
    let apk = pick_apk(&release.assets).ok_or_else(|| "release has no APK asset".to_string())?;
    let latest_version = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    Ok(UpdateInfo {
        current_version: current_version.to_string(),
        update_available: is_newer(&latest_version, current_version),
        latest_version,
        title: release
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Lips {}", release.tag_name)),
        notes: release
            .body
            .map(|b| crate::metadata::trim_description(&b, 6000))
            .unwrap_or_default(),
        published_at: release.published_at.unwrap_or_default(),
        release_url: release
            .html_url
            .unwrap_or_else(|| format!("https://github.com/{REPO}/releases")),
        apk_name: apk.name.clone(),
        apk_url: apk.browser_download_url.clone(),
        apk_size: apk.size,
        sha256,
    })
}

/// Extracts the `SHA256SUMS.txt` download URL from a release body, if any.
pub fn sums_asset_url(body: &str) -> Option<String> {
    let release: GithubRelease = serde_json::from_str(body).ok()?;
    find_asset(&release.assets, "SHA256SUMS.txt").map(|a| a.browser_download_url.clone())
}

// ---------------------------------------------------------------------------
// URL validation
// ---------------------------------------------------------------------------

/// Only GitHub release hosts may be downloaded from, so the command cannot
/// be turned into a generic file downloader.
pub fn download_url_allowed(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let host_ok = matches!(
        url.host_str(),
        Some("github.com")
            | Some("objects.githubusercontent.com")
            | Some("release-assets.githubusercontent.com")
    );
    host_ok && url.path().ends_with(".apk")
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(concat!("Lips/", env!("CARGO_PKG_VERSION"), " (auto update)"))
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|e| format!("http client: {e}"))
}

/// Fetches a small text file, with a timeout. Returns None on any failure.
async fn fetch_text(client: &reqwest::Client, url: &str, timeout: Duration) -> Option<String> {
    let fut = async {
        let response = client.get(url).send().await.ok()?;
        if !response.status().is_success() {
            return None;
        }
        response.text().await.ok()
    };
    tokio::time::timeout(timeout, fut).await.ok().flatten()
}

/// Checks the latest GitHub release. `current_version` is the app version.
pub async fn check(current_version: &str) -> Result<UpdateInfo, String> {
    let client = client()?;
    let started = Instant::now();
    let response = client
        .get(API_LATEST)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| format!("update check request: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        let hint = if status.as_u16() == 403 || status.as_u16() == 429 {
            " (GitHub rate limit, try again later)"
        } else {
            ""
        };
        return Err(format!("update check HTTP {status}{hint}"));
    }
    let body = response
        .text()
        .await
        .map_err(|e| format!("update check body: {e}"))?;

    // Optional integrity file from the same release (best effort).
    let mut sha256 = None;
    if let Some(sums_url) = sums_asset_url(&body) {
        let apk_name = parse_release(&body, current_version, None)
            .map(|info| info.apk_name)
            .unwrap_or_default();
        if let Some(sums) = fetch_text(&client, &sums_url, Duration::from_secs(10)).await {
            sha256 = sha256_from_sums(&sums, &apk_name);
        }
    }

    let info = parse_release(&body, current_version, sha256)?;
    logging::with_context(
        Level::Notice,
        "lips::update",
        "update check finished",
        serde_json::json!({
            "current": info.current_version,
            "latest": info.latest_version,
            "available": info.update_available,
            "apk": info.apk_name,
            "apkSize": info.apk_size,
            "sha256": info.sha256.is_some(),
            "elapsedMs": started.elapsed().as_millis() as u64,
        }),
    );
    Ok(info)
}

/// Cancellation flag for an in-flight APK download.
#[derive(Default, Clone)]
pub struct DownloadCancel(pub Arc<AtomicBool>);

impl DownloadCancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

fn file_name_from_url(url: &reqwest::Url) -> String {
    url.path_segments()
        .and_then(|segments| segments.last())
        .filter(|name| !name.is_empty() && name.ends_with(".apk"))
        .unwrap_or("Lips-update.apk")
        .to_string()
}

/// Downloads an APK into `dir` (usually the app cache), emitting progress
/// events through `on_progress`. Returns the final path and its SHA-256.
pub async fn download<F>(
    url: &str,
    dir: &Path,
    cancel: &DownloadCancel,
    mut on_progress: F,
) -> Result<DownloadResult, String>
where
    F: FnMut(DownloadProgress),
{
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("invalid update url: {e}"))?;
    if !download_url_allowed(&parsed) {
        return Err(format!("update url not allowed: {parsed}"));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let final_path: PathBuf = dir.join(file_name_from_url(&parsed));
    let part_path = final_path.with_extension("apk.part");

    let client = client()?;
    let started = Instant::now();
    let response = client
        .get(parsed.clone())
        .send()
        .await
        .map_err(|e| format!("update download request: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("update download HTTP {}", response.status()));
    }
    let total = response.content_length().unwrap_or(0);
    if total > MAX_APK_BYTES {
        return Err(format!("update file too large: {total} bytes"));
    }

    let mut file = tokio::fs::File::create(&part_path)
        .await
        .map_err(|e| format!("create {}: {e}", part_path.display()))?;
    let mut stream = response.bytes_stream();
    let mut hasher = Sha256::new();
    let mut written: u64 = 0;
    let mut last_emit: u64 = 0;

    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;

    while let Some(chunk) = stream.next().await {
        if cancel.is_cancelled() {
            drop(file);
            let _ = tokio::fs::remove_file(&part_path).await;
            logging::info("lips::update", "update download cancelled");
            return Err("download cancelled".into());
        }
        let chunk = chunk.map_err(|e| format!("update download stream: {e}"))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("write {}: {e}", part_path.display()))?;
        hasher.update(&chunk);
        written += chunk.len() as u64;
        if written - last_emit >= 256 * 1024 {
            last_emit = written;
            on_progress(DownloadProgress { downloaded: written, total });
        }
    }
    file.flush().await.map_err(|e| format!("flush: {e}"))?;
    drop(file);
    on_progress(DownloadProgress { downloaded: written, total });

    if total > 0 && written != total {
        let _ = std::fs::remove_file(&part_path);
        return Err(format!("incomplete download: {written} of {total} bytes"));
    }
    std::fs::rename(&part_path, &final_path)
        .map_err(|e| format!("finalize {}: {e}", final_path.display()))?;
    let sha256: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();

    logging::with_context(
        Level::Notice,
        "lips::update",
        "update downloaded",
        serde_json::json!({
            "file": final_path.file_name().map(|n| n.to_string_lossy().to_string()),
            "bytes": written,
            "elapsedMs": started.elapsed().as_millis() as u64,
            "sha256": sha256,
        }),
    );
    Ok(DownloadResult {
        path: final_path.to_string_lossy().to_string(),
        bytes: written,
        sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r##"{
      "tag_name": "v0.1.3",
      "name": "Lips v0.1.3 (arm64)",
      "body": "# Lips v0.1.3\n\n### Added\n- Auto update",
      "published_at": "2026-12-28T00:00:00Z",
      "html_url": "https://github.com/dickymuliafiqri/Lips/releases/tag/v0.1.3",
      "assets": [
        { "name": "Lips-arm64-v0.1.3.apk", "size": 64896111,
          "browser_download_url": "https://github.com/dickymuliafiqri/Lips/releases/download/v0.1.3/Lips-arm64-v0.1.3.apk" },
        { "name": "SHA256SUMS.txt", "size": 96,
          "browser_download_url": "https://github.com/dickymuliafiqri/Lips/releases/download/v0.1.3/SHA256SUMS.txt" }
      ]
    }"##;

    const LEGACY: &str = r##"{
      "tag_name": "v0.1.2",
      "name": "Lips v0.1.2",
      "body": "",
      "assets": [
        { "name": "app-arm64-v37-release.apk", "size": 1, "browser_download_url": "https://github.com/x/app-arm64-v37-release.apk" },
        { "name": "app-arm64-v38-release.apk", "size": 2, "browser_download_url": "https://github.com/x/app-arm64-v38-release.apk" }
      ]
    }"##;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("0.2.0", "0.1.2"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.99"));
        assert!(!is_newer("0.1.2", "0.1.2"));
        assert!(!is_newer("0.1.1", "0.1.2"));
        assert_eq!(parse_version("v0.1.2-beta.1"), vec![0, 1, 2]);
    }

    #[test]
    fn parses_new_release_and_picks_the_apk() {
        let info = parse_release(RELEASE, "0.1.2", Some("ab".repeat(32))).unwrap();
        assert_eq!(info.latest_version, "0.1.3");
        assert!(info.update_available);
        assert_eq!(info.apk_name, "Lips-arm64-v0.1.3.apk");
        assert_eq!(info.apk_size, 64896111);
        assert!(info.notes.contains("Auto update"));
        assert_eq!(info.title, "Lips v0.1.3 (arm64)");
        assert!(info.sha256.is_some());
    }

    #[test]
    fn same_version_is_not_an_update() {
        let info = parse_release(RELEASE, "0.1.3", None).unwrap();
        assert!(!info.update_available);
    }

    #[test]
    fn legacy_release_names_still_work() {
        let info = parse_release(LEGACY, "0.1.2", None).unwrap();
        assert_eq!(info.apk_name, "app-arm64-v37-release.apk");
        assert!(!info.update_available);
    }

    #[test]
    fn release_without_apk_is_an_error() {
        let body = r#"{ "tag_name": "v1.0.0", "assets": [ { "name": "notes.txt", "browser_download_url": "https://github.com/x/notes.txt" } ] }"#;
        let err = parse_release(body, "0.1.2", None).unwrap_err();
        assert!(err.contains("no APK"), "{err}");
    }

    #[test]
    fn reads_sha256_from_sums() {
        let sums = format!("{}  Lips-arm64-v0.1.3.apk\n{}  other.apk\n", "a".repeat(64), "b".repeat(64));
        assert_eq!(sha256_from_sums(&sums, "Lips-arm64-v0.1.3.apk"), Some("a".repeat(64)));
        assert_eq!(sha256_from_sums(&sums, "missing.apk"), None);
        assert_eq!(sha256_from_sums("short  x.apk", "x.apk"), None);
    }

    #[test]
    fn finds_the_sums_asset() {
        assert_eq!(
            sums_asset_url(RELEASE).as_deref(),
            Some("https://github.com/dickymuliafiqri/Lips/releases/download/v0.1.3/SHA256SUMS.txt")
        );
        assert_eq!(sums_asset_url(LEGACY), None);
    }

    #[test]
    fn validates_download_urls() {
        let ok = reqwest::Url::parse("https://github.com/dickymuliafiqri/Lips/releases/download/v0.1.3/Lips-arm64-v0.1.3.apk").unwrap();
        assert!(download_url_allowed(&ok));
        let redirect = reqwest::Url::parse("https://objects.githubusercontent.com/github-production-release-asset/1/x.apk").unwrap();
        assert!(download_url_allowed(&redirect));
        let http = reqwest::Url::parse("http://github.com/x.apk").unwrap();
        assert!(!download_url_allowed(&http));
        let other = reqwest::Url::parse("https://evil.example.com/x.apk").unwrap();
        assert!(!download_url_allowed(&other));
        let not_apk = reqwest::Url::parse("https://github.com/x/notes.txt").unwrap();
        assert!(!download_url_allowed(&not_apk));
    }
}
