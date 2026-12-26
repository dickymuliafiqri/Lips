# Aligner word-timing for karaoke

Status: **implemented** (M6). This replaces the proportional karaoke estimate in `ChapterView.vue` with real per-word timings.

## Decision

Open question 1 is settled as **option B, the multilingual wav2vec2/MMS CTC aligner**, using the Rust crate `voxalign` (Burn inference, CPU by default). MMS covers Indonesian (`ind`, verified on a real clip upstream) and English in one model, and runs fully offline with no Python.
Open question 2: alignment runs **automatically after each paragraph is generated** (setting `align_after_generate`, default on once the aligner is installed), plus manual buttons for one paragraph and the whole chapter. It is opt-in by installing the aligner, because it roughly doubles generation time.

## What exists

- `segments.words_json` (migration v5) holds `[{ startMs, endMs, text }]`.
- `Segment.wordsJson` comes from `list_segments`; the frontend parses it into `Segment.words`.
- `karaokeClass()` uses real timings when present and falls back to a character-share estimate otherwise.
- `src-tauri/src/aligner.rs`: aligner download, loading, per-segment and per-chapter alignment, auto-align hook in the generation job.
- `src-tauri/src/engine/align_words.rs`: matching the aligner's timed units back onto the segment's original tokens, with normalization.

## Model

- Default: `AxonPod/voxalign-mms-300m` (a voxalign-converted MMS checkpoint; `voxalign.json` + `model.bpk`).
- Stored in `app_data_dir/aligners/<id>/` with an `aligner.json` manifest.
- Downloaded from Engines → "Word aligner → Install aligner" (progress events `aligner-download-progress`).
- English can alternatively use `AxonPod/voxalign-xlsr-53-english`.

## Mechanism

1. After `synth_one` succeeds in `generate_chapter`, if the aligner is installed and `align_after_generate` is not `false`, `maybe_auto_align` runs.
2. It reads the segment WAV (16-bit PCM), calls `Aligner::align(samples, rate, text, options)` with the language detected from the text (`id` or `en`), and gets timed word elements back.
3. `match_words` maps those units onto the original tokens in order, interpolates tokens the aligner could not spell (numbers, OOV) and enforces sorted, non-overlapping, in-range timings.
4. The result is written to `segments.words_json` and emitted as `segment-aligned` (the UI highlights live). On any failure the column is left untouched and the UI keeps the estimate.

## UI

- Chapter header: **Align words** (whole chapter, skips paragraphs that already have timings).
- Per paragraph (expanded): **Align words / Re-align**.
- Engines page: the aligner card with install / cancel / progress.

## Invariants

`sorted`, non-overlapping, `startMs >= 0`, `endMs <= duration_ms + 50`, one entry per non-space token of the segment text.

## Tests

- Rust: matching (one-to-one, scrambled order, unmatched tokens interpolated, empty fallback), JSON round-trip, invariants; aligner manifest/settings tests.
- The end-to-end test with a real model and WAV is manual (the model is a large download): install the aligner, generate a paragraph, press Align words, and check the karaoke highlight.

## Known limits

- The MMS aligner is trained on Latin-script languages; Indonesian works as Latin text, but non-Latin scripts (e.g. Japanese) would need another model.
- Alignment adds CPU time per paragraph; on slow phones, disable auto-alignment in settings (`align_after_generate = false`).
