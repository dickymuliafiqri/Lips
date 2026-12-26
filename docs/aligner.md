# Aligner word-timing for karaoke

Goal: replace the proportional karaoke estimate in `ChapterView.vue` with real per-word timings so the highlight lands on the word the voice is saying.

## What exists today

- `segments.words_json` (migration v5) holds an optional JSON array `[{ startMs, endMs, text }]`.
- `Segment.words` in the frontend; `karaokeClass()` uses it when present and falls back to character-share otherwise.
- Nothing writes `words_json` yet.

## Options

| Option | How | Pros | Cons |
|---|---|---|---|
| **A. sherpa-onnx forced aligner** | Add the `sherpa-onnx` Rust crate (C API, already supports Android/iOS), download a MFA acoustic model + lexicon, align each segment's WAV against its text | Word *and* phone tiers, one library for the whole pipeline, runs offline | English MFA model exists; the Indonesian model has to be checked (MFA acoustic model availability), models are hundreds of MB |
| **B. wav2vec2 CTC aligner in Rust** | Crates `wav2vec2-rs`, `voxalign` or `rlx-wav2vec2-asr` on `ort` + a multilingual wav2vec2 ONNX (MMS is multilingual, Indonesian included) | Small model (~300 MB for full, quantized less), pure ONNX, can run on mobile | Extra model per language family; needs a lexicon/G2P for the target language |
| **C. Engine-native timings** | Supertonic's duration predictor already returns per-token durations; map tokens → words | No extra model, free | Token space is the model's internal text ids, not words; mapping is approximate and engine-specific |
| **D. Piper phoneme durations** | VITS duration predictor output per phoneme | Same engine, no extra model | Requires exposing intermediate ONNX outputs; not all exports include them |

Recommendation: **B** for Indonesian (MMS wav2vec2 is multilingual and works with `ort` we already use), with **A** as the reference implementation for English.

## Mechanism (chosen design)

1. After a segment is synthesized (`synth_one`), if an aligner model is installed and the setting `align_after_generate` is on, run alignment on the WAV + segment text.
2. Normalize the aligner's word intervals to the segment's own text tokens (lowercase, strip punctuation) and match them back to the original word spans in order.
3. Store the result in `segments.words_json`. Never overwrite on failure: leave `NULL` and keep the estimate.
4. The UI reads `segment.words` (already wired).

## Data shape

```json
[{ "startMs": 0, "endMs": 220, "text": "Pada" }, { "startMs": 220, "endMs": 540, "text": "suatu" }]
```

Invariants: sorted, non-overlapping, `startMs >= 0`, `endMs <= duration_ms + 50`, one entry per non-space token of the segment text.

## Requirements

- Aligner model asset (~100-300 MB) downloaded like engines, stored in `app_data_dir/aligners/<id>/`, with a manifest (`aligner.json`: id, language(s), model files, sample rate, lexicon path).
- A new command `align_segment(segment_id)` and a batch `align_chapter(chapter_id)` with progress events.
- A setting to disable auto-alignment (CPU cost) and a per-segment "Re-align" button.
- Tests: matching function (aligner tokens ↔ original tokens), JSON round-trip, and a fixture WAV + text pair aligned end to end once a model is present.
- Mobile: alignment on `ort` with CPU EP is fine; keep it optional because it roughly doubles generation time.

## Open questions

1. Which exact Indonesian acoustic model (MFA id model, or MMS wav2vec2 checkpoint) to standardize on?
2. Auto-align every segment, or only when the user opens karaoke mode / a chapter?
