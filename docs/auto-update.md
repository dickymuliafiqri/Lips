# In-app auto update

Status: plan (not implemented)

Goal: the app checks GitHub Releases for a newer version, tells the user what
changed, downloads the APK with progress, and opens Android's installer to
install it, with the WebView not having to stay in the foreground.

## 1. Evidence and constraints

From the live GitHub API (`GET /repos/dickymuliafiqri/Lips/releases/latest`,
checked 2026-12-27, before the workflow redesign):

```json
{
  "tag": "v0.1.2", "name": "Lips v0.1.2", "published": "2026-12-27T09:31:14Z",
  "body": "# Lips v0.1.2 ...",
  "assets": [
    { "name": "app-arm64-v37-release.apk", "size": 64896111,
      "ct": "application/vnd.android.package-archive",
      "url": "https://github.com/dickymuliafiqri/Lips/releases/download/v0.1.2/app-arm64-v37-release.apk" },
    { "name": "app-arm64-v38-release.apk", "size": 64896111, ... }
  ]
}
```

Target shape after the redesign:

```json
{
  "tag": "v0.1.3", "name": "Lips v0.1.3 (arm64)", "published": "...",
  "body": "## [v0.1.3] - ...",
  "assets": [
    { "name": "Lips-arm64-v0.1.3.apk", "size": 64896111,
      "ct": "application/vnd.android.package-archive",
      "url": "https://github.com/dickymuliafiqri/Lips/releases/download/v0.1.3/Lips-arm64-v0.1.3.apk" },
    { "name": "SHA256SUMS.txt", "size": 96, "ct": "text/plain" }
  ]
}
```

Facts that shape the design:
- **One release holds exactly one APK.** Releases used to pile up multiple
  builds (v37 and v38 above were two CI runs of the same tag). The workflow now
  keeps a single asset named after the app version:
  `Lips-arm64-v<version>.apk` (e.g. `Lips-arm64-v0.1.2.apk`), plus
  `SHA256SUMS.txt`. Re-running a tag removes earlier assets before uploading.
- The release title is `Lips v<version> (arm64)` and the tag is
  `v<version>`; the workflow refuses to run when the tag does not equal
  `src-tauri/tauri.conf.json` `version` (also checked against
  `src-tauri/Cargo.toml`).
- The updater therefore selects the first asset whose name matches
  `^Lips-arm64-v.*\.apk$`, and can verify its SHA-256 against
  `SHA256SUMS.txt` when present.
- The app's own version is `tauri.conf.json` `version` (also compile-time via
  `CARGO_PKG_VERSION` in Rust).
- The repo is public, so no token is needed. Unauthenticated GitHub API limit
  is 60 requests/hour per IP, plenty for a user-triggered check.
- On Android, installing an APK requires the `REQUEST_INSTALL_PACKAGES`
  permission (user grants it per-app in system settings) and a
  `FileProvider` URI with `FLAG_GRANT_READ_URI_PERMISSION`; the system
  installer asks the user to confirm.

## 2. Architecture

Two independent halves:

### A. Rust backend (`src-tauri/src/update.rs` + `update_commands.rs`)

- `update_check() -> UpdateInfo`:
  - `GET https://api.github.com/repos/dickymuliafiqri/Lips/releases/latest`
    with headers `Accept: application/vnd.github+json`, `User-Agent: Lips/0.1`,
    `X-GitHub-Api-Version: 2022-11-28`.
  - Parse `tag_name`, `name`, `body`, `published_at`, `assets[]`.
  - Pick the APK asset: the asset whose `name` matches
    `^Lips-arm64-v.*\.apk$` (legacy fallback: `^app-arm64-v.*-release\.apk$`,
    then any `.apk`).
  - Compare semver: strip a leading `v`, split on `.`, compare numerically
    against `env!("CARGO_PKG_VERSION")`.
  - Returns `{ currentVersion, latestVersion, updateAvailable, title, notes,
    publishedAt, releaseUrl, apkName, apkUrl, apkSize, sha256? }`.
  - Failures (offline, rate limit, unparsable) return an error string; the UI
    shows it quietly and never blocks anything else.
  - Logged to `lips::update` (check, versions, asset chosen).
- `update_download(url, fileName?) -> DownloadResult`:
  - Validates the URL: https, host `github.com` /
    `objects.githubusercontent.com` / `release-assets.githubusercontent.com`
    and path containing `/dickymuliafiqri/Lips/releases/download/` or ending
    `.apk`.
  - Streams to `<cacheDir>/updates/<apkName>` (or `<appData>/updates/` when
    cache is not available) with `.part` suffix + rename at the end.
  - Emits `update-download-progress` events `{ downloaded, total }` ~every
    256 KB; supports cancellation via an `AtomicBool` in managed state
    (`update_cancel_download()`).
  - Verifies the final size equals `content-length` (and optional SHA-256 if a
    `.sha256` asset is added to releases later).
  - Returns `{ path, bytes }`.

### B. Android native install (`native/android/UpdateInstaller.kt`)

Android cannot silently install an APK; it opens the system installer:

- `UpdateInstaller.install(context, apkPath: String) -> String` (returns an
  error code or empty on success):
  1. `canRequestPackageInstalls()` on API 26+: if false, open
     `Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES` for this package and return
     `"permission-required"` so the UI can tell the user to allow it and retry.
  2. Build a `content://` URI with `FileProvider` (authority
     `${packageName}.fileprovider`) and call
     `Intent(Intent.ACTION_VIEW).setDataAndType(uri,
     "application/vnd.android.package-archive").addFlags(FLAG_GRANT_READ_URI_PERMISSION
     or FLAG_ACTIVITY_NEW_TASK)` + `startActivity`.
- `file_paths.xml` (the Tauri template already ships one) needs an
  `<cache-path name="updates" path="updates/" />` entry; add it in the CI
  "Install native playback bridge" step (manifest patch section) so the
  generated project has it.
- Manifest: add `<uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />`
  in the same CI patch.
- JS bridge: `window.LipsNative.installApk(path)`, plus
  `canInstallApk()` for the UI.
- Because the download and install hand-off are native, they survive the
  WebView being paused: a foreground `dataSync` service (`LipsUpdateService`,
  same pattern as `LipsGenerationService`) keeps the download alive with a
  progress notification and triggers the installer when it finishes.

### C. Frontend

- `src/lib/updater.ts`: typed `checkForUpdate()`, `downloadUpdate()`,
  `installUpdate(path)`, `nativeUpdateAvailable()` helpers; listens to
  `update-download-progress`.
- `src/stores/update.ts` (Pinia): `status` (`idle` | `checking` |
  `available` | `downloading` | `ready` | `error`), `info`, `progress`,
  `downloadedPath`; `check()`, `download()`, `cancel()`, `install()`.
- Check timing:
  - Settings page: a "Check for updates" button that always runs immediately
    and shows the result.
  - On startup: one silent check, at most once per 24 hours (timestamp in
    `localStorage` key `lips.update.lastCheck`), and only when online
    (`navigator.onLine`). Result shown as a small banner on the Library page
    ("Update v0.2.0 available") plus a dot on the Settings nav item; never a
    blocking dialog.
- Update dialog (`src/components/common/UpdateDialog.vue`):
  - Shows current → latest version, release notes (rendered as plain text with
    line breaks, no raw HTML), APK size.
  - "Download update" → progress bar with bytes and percentage, cancel button.
  - When the file is ready: "Install update" → calls the native installer,
    with a hint if `REQUEST_INSTALL_PACKAGES` is missing.
  - Error states: offline, rate limited (show HTTP status), download failed
    (retry).
- Settings "About" gets an "Updates" row showing the current version and a
  "Check now" action.
- Logs: `lips::update` entries for check/download/install (with bytes and
  elapsed, never full URLs with tokens).

## 3. Data and compatibility

- No database migration: update state is transient (store in memory and
  `localStorage` for the last check timestamp and last notified version).
- The download path is under the cache dir, so Android can reclaim it; the
  installed APK is deleted after a successful install (or on next check).
- Version comparison must treat `0.1.2` vs `0.2.0` numerically and ignore
  the CI suffix in asset names.

## 4. CI changes

- Still tag-triggered (`v*`). The tag must equal the app version; the workflow
  publishes `Lips-arm64-v<version>.apk` plus `SHA256SUMS.txt` and removes any
  previous asset on that tag, so a release never has more than one APK.
- Optionally attach a machine-readable `latest.json` to the release
  (`tag`, `version`, `apk`, `sha256`, `size`) so the updater does not have to
  parse GitHub's tag naming; falls back to the current scheme when absent.

## 5. Permissions

- `android.permission.INTERNET` already present.
- `android.permission.REQUEST_INSTALL_PACKAGES` new (manifest patch in CI).
- `FileProvider` already declared by the Tauri template; add the
  `<cache-path name="updates" path="updates/" />` path.

## 6. Tests

- Rust unit tests for semver comparison (`0.1.2 < 0.2.0 < 0.10.0`), asset
  selection (multiple APKs, missing APK, non-apk assets), release JSON parsing
  with a fixture copied from the live response above, and URL validation
  (host allow-list).
- Download test with a local fixture server is optional; the core parsing and
  file naming are pure functions.
- Manual acceptance on device:
  1. Install v0.1.2, bump to v0.1.3 via tag → app shows "Update v0.1.3
     available" with notes.
  2. Tap download → progress runs, screen off keeps it going.
  3. Tap install → first time opens "allow install from this source", after
     enabling it the system installer opens and installs; app restarts on the
     new version.
  4. Airplane mode → check shows an offline error, everything else works.
  5. Logs page shows `lips::update` entries.

## 7. Risks and mitigations

| Risk | Mitigation |
|------|------------|
| System blocks sideload install | Explain and deep-link to the per-app "unknown sources" setting; retry after enabling |
| GitHub API rate limit (60/h/IP) | Only check on demand or once per 24 h, cache last result |
| Release body has markdown/HTML | Render as plain text (no v-html) |
| Many APKs per release | Workflow enforces exactly one APK per release; updater picks by name pattern + SHA256SUMS |
| Partial/aborted downloads | `.part` file + size check before showing "Install" |
| WebView paused mid-download | Native `dataSync` foreground service owns the download |
| Version parse differences | Strip leading `v`, numeric compare, env CARGO_PKG_VERSION as truth |

## 8. Milestones

- M1 (done): Rust `update_check` + `update_download` + `update_cancel_download`,
  release parsing, version compare, SHA-256 from `SHA256SUMS.txt`, URL
  validation, fixture tests, `lips::update` logs.
- M2 (done): native `UpdateInstaller` (FileProvider + unknown-sources flow),
  `LipsUpdateService` (`dataSync` keep-alive), JS bridge methods, CI manifest
  patch (`REQUEST_INSTALL_PACKAGES`, service) and FileProvider `updates/` path.
- M3 (done): updater store, startup check (24 h), UpdateDialog with progress
  and install guidance, Updates row in Settings/About, Library banner.
- Next: device acceptance (§6) and an updater-specific tag exercise.
