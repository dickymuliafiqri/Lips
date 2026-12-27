//! Update commands: check the latest GitHub release and download its APK.

use std::sync::{Arc, Mutex};

use tauri::{Emitter, Manager, State};

use crate::logging::{self, Level};
use crate::update::{self, DownloadCancel, DownloadProgress, DownloadResult, UpdateInfo};

type CmdResult<T> = Result<T, String>;

/// Shared handle of the in-flight download, so it can be cancelled from the
/// UI while the download command is still running.
#[derive(Default, Clone)]
pub struct UpdateDownloadState(pub Arc<Mutex<Option<DownloadCancel>>>);

/// Checks the latest GitHub release against the running app version.
#[tauri::command]
pub async fn update_check() -> CmdResult<UpdateInfo> {
    update::check(env!("CARGO_PKG_VERSION")).await
}

/// Downloads an APK from the latest release to the app cache directory and
/// emits `update-download-progress` events. Cancellable via
/// [`update_cancel_download`].
#[tauri::command]
pub async fn update_download(
    app: tauri::AppHandle,
    state: State<'_, UpdateDownloadState>,
    url: String,
) -> CmdResult<DownloadResult> {
    let cancel = DownloadCancel::default();
    {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        if guard.is_some() {
            return Err("an update download is already running".into());
        }
        *guard = Some(cancel.clone());
    }

    let cache_dir = app
        .path()
        .app_cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("updates");
    logging::with_context(
        Level::Notice,
        "lips::update",
        "update download started",
        serde_json::json!({ "url": url, "dir": cache_dir.to_string_lossy() }),
    );

    let app_for_progress = app.clone();
    let result = update::download(&url, &cache_dir, &cancel, move |progress: DownloadProgress| {
        let _ = app_for_progress.emit(update::DOWNLOAD_EVENT, &progress);
    })
    .await;

    if let Ok(mut guard) = state.0.lock() {
        *guard = None;
    }
    match &result {
        Ok(done) => logging::with_context(
            Level::Notice,
            "lips::update",
            "update download finished",
            serde_json::json!({ "path": done.path, "bytes": done.bytes }),
        ),
        Err(err) => logging::with_context(
            Level::Error,
            "lips::update",
            "update download failed",
            serde_json::json!({ "error": err }),
        ),
    }
    result
}

/// Requests cancellation of the in-flight download.
#[tauri::command]
pub async fn update_cancel_download(state: State<'_, UpdateDownloadState>) -> CmdResult<()> {
    let guard = state.0.lock().map_err(|e| e.to_string())?;
    if let Some(cancel) = guard.as_ref() {
        cancel.cancel();
        logging::info("lips::update", "update download cancel requested");
    }
    Ok(())
}
