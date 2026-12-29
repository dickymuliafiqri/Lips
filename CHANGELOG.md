# Changelog

All notable changes to Lips are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

**How releases work:** cutting a new version means pushing a tag
(`v<major>.<minor>.<patch>`, or a legacy `apk-<sha7>` tag). Only then does CI
run: it builds the signed APK, generates a section for the release from the
commits since the previous tag, prepends it to this file (right under
`[Unreleased]`), commits it back as `chore(changelog): update for <tag>`
[with the skip-ci marker], and uses that section as the GitHub Release body.
Curated, human-written summaries live in the versioned sections below
(starting with `[0.1.0]`); the per-release `## [<tag>] - <date>` sections are
the machine-generated release log.

## [Unreleased]











## [v0.1.6] - 2026-12-29

### Added

- stay-awake button, reliable autoplay with playback after generation, scroll to last heard (`c2b3e3a`)

## [v0.1.5] - 2026-12-28

### Fixed

- real update check state in dialog; stop autoplay chaining without playback (`27c254e`)

## [v0.1.4] - 2026-12-28

### Added

- reading experience - running titles, active chain, recent listening, autoplay, auto generate (`1ab9917`)

## [v0.1.3] - 2026-12-27

### Added

- auto update, voice selector, collapsible volumes, speech text normalization (`464ca65`)

### Fixed

- raw string delimiter in update tests (`70f9caa`)

## [v0.1.2] - 2026-12-27

### Fixed

- use the Lips adaptive icon; rename author credit; bump 0.1.2 (`7732758`)

### Documentation

- record the v0.1.2 release section (`02f8927`)

## [v0.1.2] - 2026-12-27

### Fixed

- use the Lips adaptive icon; rename author credit; bump 0.1.2 (`203000a`)

## [v0.1.1] - 2026-12-27

### Added

- Support and About in Settings, plain-language copy, dialog insets (`1b650a9`)

### Fixed

- pick the previous tag by ancestry, not creation date (`edb488a`)

### Documentation

- fill the v0.1.0 release section (`d2eb267`)

## [v0.1.0] - 2026-12-27

### Documentation

- friendly README with app preview screenshots (`b08049e`)
- English default with Bahasa Indonesia translation (`bd10aed`)
- mimic marmalade-tts-android layout in English and Indonesian (`d7cd485`)

### Continuous Integration

- build and publish only on version tags (`e82e153`)

## [apk-62f968d] - 2026-12-27

### Added

- complete CHANGELOG and auto-generate release sections in CI (`f33e4f3`)

### Chores

- trigger release build (`62f968d`)

## [0.1.0] - 2026-12-27

First complete release of Lips: a local audiobook generator (paste or import
text → split into paragraphs → synthesize per paragraph with on-device TTS →
play, resume and export), with background generation/playback on Android.

### Added

- Project scaffold (M0/M1): Tauri 2 + Vue 3 + Vite app with SQLite, novel
  library and chapter views; paste text or import `.txt`; paragraph splitting
  (blank-line paragraphs, sentence chunks, hard-split fallback).
- Piper TTS engine (ONNX) with Hugging Face model download, engine manifest
  storage, first-run setup wizard, engines manager, per-segment synthesis
  and a mini player (M2).
- Real pure-Rust espeak-ng phonemizer with a rule-based fallback, plus ArboTTS
  Nina/Omar v3 Indonesian engines in the catalog.
- Chapter generation job (M3): generate all / resume / stop / skip / retry,
  per-segment progress events, playback speed and resume position.
- Per-chapter engine/effort picker (Low/Medium/High) with per-paragraph
  effort and regenerate; expandable paragraph cards.
- Supertonic 3 engine adapter (4-graph ONNX pipeline, 10 voices, Indonesian +
  English) with multi-file model downloads; recommended default engine.
- Audio export: MP3 (LAME encode, ID3 tags, chapter markers) and WAV per
  chapter, plus whole-book export.
- Volumes above chapters; follow-along scrolling with estimate-based karaoke
  highlighting; floating follow toggle and scroll-to-top button.
- Speed tilt control in the mini player (centered 0.5×–2.5× around 1×).
- Full CRUD for novels, volumes, chapters and paragraphs, with generated
  audio cleanup on delete; editing chapter text re-splits and discards audio.
- Per-chapter resume spots with a two-step restart confirmation when playback
  would rewind past the remembered spot.
- Background execution on Android: detached Rust generation/download jobs
  (progress via events + database resync), a `mediaPlayback` foreground
  service with a native MediaPlayer queue and MediaSession controls, and
  playback spots persisted in the database (migration v6).
- Structured application logging: RFC 5424 severities (emerg…debug), JSON
  Lines records stored in a capped `app_logs` ring buffer (migration v7) and
  mirrored to rotating files; a Logs page with level/source/search filters,
  capture-level control and JSONL/text export; instrumentation across Rust,
  frontend and the Android service.
- Independent generation foreground service (`dataSync`) with its own
  notification: live progress bar, chronometer, elapsed time, ETA, done /
  remaining / failed counts and the paragraph currently being generated —
  generation no longer depends on the player being alive.
- Online metadata search when adding or editing a novel: Open Library,
  AniList and WebNovel providers with ranking, deduplication and throttling;
  suggestions fill title, author, description, genres and cover. Covers are
  downloaded into app storage (host allow-list, 5 MB cap) and shown on library
  cards and the book page; metadata sources can be toggled in Settings
  (migration v8).
- PDF volume importer: pick a volume PDF and it becomes one new Volume with
  chapters split by the PDF table of contents — outline/bookmark tier,
  large-font heading tier, printed-TOC tier and heading-pattern tier with
  cross-validation, header/footer stripping and an editable preview dialog.
- New app icon (smiling lips mark: maroon rim, mauve arc, pink lower lip,
  thin white crescent on cream) with all platform sizes regenerated.
- Settings panel (appearance, reading/export preferences), Android project
  initialization and a CI workflow that builds signed split-per-ABI arm64
  APKs and publishes GitHub Releases.

### Changed

- Standard Tauri layout: frontend at the repository root beside `src-tauri/`.
- UI redesigned with the project's anti-slop design rules; display font
  switched to Inter; warm tokenized palette with a single amber accent.
- Engines page: language selector, compact rows, recommended engine first,
  others behind a "Show other engines" toggle.
- Mobile flow: add novel → volume → chapter, safe-area padding, solid bottom
  navigation over the gesture bar, theme applied on first paint.
- Aligner-based karaoke was replaced by a character-share estimate (the
  aligner was too resource-heavy for mobile).

### Fixed

- Chapter generation keeps the selected engine/effort when applying options,
  and re-rendered paragraphs bust the webview audio cache.
- Opening a chapter no longer replaces the currently playing queue.
- Generated paragraphs join an active playback queue and continue playback
  automatically when it was waiting at the end.
- Android build: per-target `-fPIC` flags for C dependencies, signed release
  builds from GitHub secrets, arm64-only split APK (armv7 has no ONNX Runtime
  prebuilt; x86_64 fails to link), leftover share plugin registrations removed.
- Native playback on Android: correct public paths for the database and audio
  files (`filesDir/com.lips.audiobook`), MediaSession duration published after
  audio is prepared so lock-screen sliders work, and several Kotlin compile
  fixes (Float playback speed, `NotificationChannel`, `@JvmField` setters).
- Metadata search: request bodies without the reqwest `json` feature, dedupe
  when authors are compatible, and cover filename hashing.
- Resume-marking regressions and related borrow errors in book deletion.

### Removed

- voxalign MMS word-timing aligner (implemented, then reverted for being too
  resource-heavy on mobile; the unused `words_json` column remains).
- sharekit plugin (its AAR targets android-35 and breaks the android-36
  build); sharing became a documented no-op.

[Unreleased]: https://github.com/dickymuliafiqri/Lips/compare/apk-3956e63...HEAD
[0.1.0]: https://github.com/dickymuliafiqri/Lips/releases/tag/apk-3956e63
