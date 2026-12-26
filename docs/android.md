# Building Lips for Android

APK builds run only in GitHub Actions (`.github/workflows/build-apk.yml`), not on the local machine: a Rust Android cross-build fills tens of GB of disk.

## Workflow

On every push to `master`/`main`, a pull request, or manual dispatch:

1. Installs Node 22, pnpm 11, the Rust stable toolchain with the four Android targets (`rust-toolchain.toml`) and Java 17.
2. Installs the Android SDK packages (`platforms;android-36`, `build-tools;36.0.0`, `ndk;26.3.11579264`) plus the Linux/GStreamer libraries Tauri needs for cross-compiling.
3. Runs `pnpm install`, the Rust unit tests (`cargo test`), `pnpm tauri android init --ci`, then `pnpm tauri android build --apk --target aarch64`.
4. Uploads the APK as the `lips-apk` artifact, and on pushes to `master` attaches it to a GitHub release tagged `apk-<short sha>`.

## Minimum SDK

`minSdkVersion` is 26 (Android 8.0), set in `src-tauri/tauri.conf.json` under `bundle.android`.

## Local development

Desktop development stays local (`pnpm tauri dev`). The Android project under `src-tauri/gen/` is generated and gitignored; the CI generates it fresh.
