# Voice selector

Status: plan (not implemented)

Goal: choose which voice an engine speaks with, everywhere it matters: the
chapter picker, per paragraph, the engines page (with a preview), and the setup
wizard. Supertonic ships 10 voices (F1-F5, M1-M5) that currently cannot be
selected at all: every synthesis uses the first manifest voice.

## 1. Current state (from the code)

- `engine/catalog.rs`: `CatalogVoice { id, name, language, gender }`.
  `SUPERTONIC_VOICES` lists F1-F5/M1-M5 but every entry has `language: "en"`,
  even though the model reads Indonesian too. Piper/Arbo engines have one
  `speaker_0` voice.
- `engine/store.rs`: install writes the `engines` and `voices` tables
  (`voices.id = "<engine>/<voice>"`), and the manifest keeps
  `Vec<EngineVoice>`.
- `engine/supertonic.rs`: `load()` reads `<voice_id>.json` for each manifest
  voice into `voices: HashMap<String, VoiceStyle>`, and
  `style_for(voice_id)` silently falls back to the first voice.
- `engine_commands.rs`: `pick_voice(manifest, voice_id)` validates a voice id
  against the manifest and otherwise takes the first one. `SynthRequest`
  carries `voice_id`.
- The database already has `segments.voice_id` and `update_segment_options` /
  `update_chapter_options` already accept `voice_id`, but the UI always sends
  `voiceId: null` (`ChapterView.vue`).
- `EnginesView.vue` lists the voices of an engine, but the preview button is
  disabled (`title="Preview is available after installing"`).
- Nothing persists "the user's preferred voice for this engine".

So most of the plumbing exists; what is missing is a setting, a picker, the
wiring, and a preview.

## 2. Data model

No migration needed:

- Preferred voice per engine: `settings` key `default_voice:<engineId>` =
  `<voiceId>` (the settings table already exists and travels with backups).
- Per paragraph: the existing `segments.voice_id` column.
- Per chapter job: written into `segments.voice_id` for pending rows, exactly
  like `engine_id`/`effort` today.

Catalog cleanup (code only):

- Give every Supertonic voice the languages the model actually covers
  (`language: "multi"` in the catalog, the engine languages are shown in the
  UI) and keep the gender.
- Rename display names to be useful: Supertonic `F1` -> `F1 (female)`,
  Piper `speaker_0` -> `Default`.

## 3. Backend API (Rust)

New/changed commands in `engine_commands.rs`:

```rust
/// Voices of one installed engine, as the UI should show them.
list_engine_voices(engine_id: String) -> Vec<EngineVoiceInfo>
//   EngineVoiceInfo { id, name, language, gender, is_default, is_available }
//   is_available = the style file / speaker id exists on disk.

/// Persists the preferred voice for an engine (settings table).
set_default_voice(engine_id: String, voice_id: String) -> ()
get_default_voice(engine_id: String) -> Option<String>

/// Short sample of a voice, synthesized on the fly.
preview_voice(engine_id: String, voice_id: String) -> PreviewResult
//   PreviewResult { audio_file: String, duration_ms: u64 }
//   Writes to <appData>/previews/<engine>-<voice>.wav (overwritten each time).
//   Fixed sample text per language (id/en) so previews are comparable:
//     id: "Halo, ini contoh suara untuk novelmu. Selamat mendengarkan."
//     en: "Hello, this is a sample of the voice. Enjoy your audiobook."
```

Behavior changes:

- `pick_voice` (engine_commands.rs): priority becomes
  paragraph `voice_id` -> `default_voice:<engineId>` setting -> first manifest
  voice. Today it ignores the setting, so a chosen default would have no
  effect on paragraphs whose `voice_id` is null.
- `generate_chapter(..., voice_id: Option<String>)` and
  `update_chapter_options(..., voice_id)` already write `engine_id`/`effort`
  for pending rows; extend them to write `COALESCE(voice_id, voice_id)` the
  same way (null keeps the row's value).
- `synth_one` already returns the effective `voice_id` in `SegmentDone`, so
  the UI can show what was actually used after fallbacks.
- Preview runs under the same `EngineLoader` lock as generation: if a chapter
  job is running, the preview returns `"generation is running"` instead of
  queueing a second synthesis. It is also rate-limited to one preview per
  1.5 s per process (simple `Mutex<Instant>`), and logged to `lips::tts`.

## 4. Frontend UX

### Chapter page (primary)

Next to the "Voice engine" picker, add a **Voice** select showing the voices
of the selected engine (`engines` store loads them via `list_engine_voices`).

- Changing it calls `set_default_voice(engineId, voiceId)` immediately, so the
  choice sticks for this engine.
- The chapter's Generate/Apply actions pass `voiceId`, so pending paragraphs
  are rendered with it.
- When paragraphs were rendered with a different voice, the existing "Some
  paragraphs used different settings" line mentions the voice too
  (`hasStaleAudio` already compares effort/engine; extend it to voice).
- The expanded paragraph card gets a small voice select next to the effort
  chips (calls `update_segment_options` with `voiceId`), plus a "Preview"
  button for the current voice.

### Engines page

- The voice chips become selectable rows: name, language, gender, a star to
  set default, and a play button that calls `preview_voice` and plays the WAV
  through the existing audio element (web) or the native player (Android,
  reuse `player`/`<audio>` in the page, not the background service).
- A short note when Supertonic is installed: "All voices read both Indonesian
  and English; the difference is timbre."

### Setup wizard

- After picking an engine in step 2, show its voices with a preview button and
  a default selection (first voice), stored with `set_default_voice`.

### Mini player / player page

- The track chip already shows the engine; add the voice (`engineName ·
  voiceName`) when it is not the engine default.

## 5. Cover/labels and text

All new labels follow the plain-language style of the rest of the app:
"Voice", "Use as default", "Preview", "Preview unavailable while generating".

## 6. Edge cases

| Case | Behavior |
|------|----------|
| Voice style file missing after a partial install | `is_available: false`, disabled row with "reinstall the engine" |
| Engine has one voice (Piper, Arbo) | Picker hidden; voice name shown as a chip |
| Default voice deleted with the engine | Settings row removed on `delete_engine` |
| Preview while generating | Error message, no second synthesis |
| Preview spam | 1.5 s throttle, last request wins (previous audio element reused) |
| Voice changed after audio exists | Paragraphs keep their audio; "Apply to all & remake" re-renders with the new voice |
| Re-rendered paragraph | Existing behavior: new audio at the same path, queue/duration refreshed |

## 7. Tests

Rust:
- `pick_voice` priority: paragraph voice > engine default setting > first.
- `list_engine_voices` marks the stored default and unavailable files.
- `set_default_voice` persists and `get_default_voice` reads it back; deleting
  an engine removes its default voice setting.
- `preview_voice` writes a non-empty WAV for a fixture engine (skipped when
  the model is not installed, consistent with the existing engine tests).
- `update_chapter_options` keeps an existing `voice_id` when null is passed.

Frontend: `pnpm build` (vue-tsc).

Device acceptance:
1. Install Supertonic, open a chapter, pick F2 in the Voice select, generate one paragraph, confirm it sounds different from F1 and the paragraph chip shows F2.
2. Preview two voices from the Engines page.
3. Set M3 as default, add a new chapter, generate: it uses M3 without touching the picker.
4. Regenerate one paragraph with a per-paragraph voice override.
5. Logs page shows `lips::tts` preview and synthesis entries with the voice id.

## 8. Milestones

- M1 (done): catalog cleanup, `list_engine_voices`, default voice
  setting get/set, `pick_voice` priority, `voice_id` in chapter options,
  Rust tests.
- M2 (done): voice select in ChapterView, stale-audio voice compare,
  per-paragraph voice select, wiring into generate/apply.
- M3 (done): `preview_voice` (+ `PreviewGate` throttle, blocked while a chapter
  job runs), play/star buttons on the Engines page, setup wizard voice choice,
  voice chip in the player and mini player.
