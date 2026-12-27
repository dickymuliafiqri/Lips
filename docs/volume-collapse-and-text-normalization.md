# Volume collapse and text normalization

Status: plan (not implemented)

Two independent features:
1. Collapsible chapters inside a volume on the novel page (BookView), so a
   volume with many chapters does not stretch the page.
2. Speech text normalization before synthesis (ellipsis `...`/`..`, repeated
   punctuation, symbols, digits, etc.), so the engine does not stop at every
   dot or choke on symbols.

## Part 1: collapse chapters inside a volume

Current state (`src/views/BookView.vue`):
- Every volume renders its chapters as an `<ol>` unconditionally
  (lines ~377–415 for volumes, ~424–463 for unfiled chapters).
- Volume header shows `Volume N`, title, chapter count, then buttons:
  Edit volume, Delete volume, + Chapter.
- No persisted UI state exists for this yet.

Design:
- One `expandedVolumes` map (Pinia or a ref in BookView, persisted per book
  to `localStorage` under `lips.book.volumes.<bookId>` so the choice survives
  reloads). Default: the **first volume expanded**, others collapsed, unless
  the book has only one volume (then expanded).
- Each volume header becomes a toggle button (whole title row is clickable,
  with a chevron that rotates; the action buttons stop propagation so they
  keep working):
  - collapsed label: `Volume 12 · 20 chapters` plus a chevron pointing down;
  - expanded label: same plus chevron up;
  - `aria-expanded` set correctly, `aria-controls` pointing to the list id.
- Collapsed state hides the chapter list and the "no chapters yet" note; a
  compact line stays: `20 chapters · tap to show` (or `Empty volume`).
- Chapters without a volume (legacy group) get the same toggle, remembered
  under key `unfiled`.
- Persist through `localStorage` only: no DB migration needed. Unknown book
  ids fall back to defaults.
- Animation: reuse the existing `.rise` / transition utility with a
  max-height or simply v-show; no heavy transition needed.

Files: `src/views/BookView.vue`, optionally a small
`src/lib/uiState.ts` helper for the persisted map, plus a node test for the
default-expanded logic if put in a lib.

## Part 2: speech text normalization

### What happens today (from the code)

- `engine/audio.rs::normalize_text` runs for every synthesis call (both Piper
  and Supertonic via `text_to_sentences`):
  - strips `<...>` tags;
  - maps curly quotes to ASCII, `—` to ` - `, `–` to `-`, `…` (single
    character U+2026) to `...`, NBSP to space;
  - expands `e.g.` → "for example", `i.e.` → "that is", `&` → "dan";
  - drops URL/e-mail tokens;
  - collapses whitespace.
- `split_sentences` splits on `.`, `!`, `?` **one dot at a time**, so
  "Halo..." becomes three sentence chunks "Halo.", "."
  (actual behavior: after the first dot, the next dot starts a new chunk with
  no letters). The final chunk gets a terminal dot via `ensure_terminal`.
  This is exactly why the model stops after the first dot.
- `supertonic::preprocess_text` also replaces brackets/slashes with spaces and
  wraps `<lang>...</lang>`, and `text_to_ids` drops characters not present in
  the model's indexer.
- `phonemize::tokenize` keeps only `. , ! ? ; :` as punctuation, and drops
  every other symbol silently.

### Problems to fix

1. `...` (three or more dots), `..` (two dots), `....`, `. . .` are split into
   separate sentences or read as a series of stops.
2. Repeated exclamation/question marks (`!!`, `!?`, `?!?!`, `!!!`) become
   multiple sentence chunks.
3. Unicode ellipsis `…` is converted to `...` then split (same bug).
4. Stray symbols that TTS cannot pronounce: `~`, `♪`, `→`, `※`, `★`, `•`,
   `／`, full-width punctuation, emoji, zero-width characters, soft hyphens,
   `-` used as a break, `_`, etc.
5. Digits and number formats: `1.000.000`, `12:30`, `1999`, `lvl 9999`,
   `99,99%`, ordinals (`1st`), currency (`Rp 10.000`, `$5`). Supertonic's
   indexer accepts digits but English/Indonesian number reading quality
   differs; decide whether to spell out numbers or keep digits (currently
   kept; Piper maps digits to number phonemes).
6. Multiple spaces / NBSP / tabs inside sentences.
7. Acronyms and all-caps (`LVL`, `TTS`), which some engines spell out letter
   by letter.
8. Language detection: normalization should be language-aware only where it
   matters (e.g. "dan" vs "&").

### Proposed normalization pipeline

Add a dedicated module `src-tauri/src/engine/speech_text.rs` with a pure
function `normalize_for_speech(text: &str, lang: Lang) -> String`, called from
`audio::text_to_sentences` (single entry point for both engines), replacing
the ad-hoc parts of `audio::normalize_text`. Keep `normalize_text` as a thin
wrapper for backwards compatibility of existing tests.

Steps (ordered):

1. **Character cleanup**
   - zero-width/format chars (`\u{200B}`, `\u{200C}`, `\u{200D}`, `\u{FEFF}`,
     soft hyphen `\u{00AD}`) removed;
   - `<...>` markup stripped (existing), entities `&amp;` `&quot;` `&#39;`
     `&nbsp;` decoded first;
   - NBSP/tabs → space; collapse repeated spaces; trim.
2. **Ellipsis and repeated punctuation (the core fix)**
   - `…` and `...`/`..`/`. . .` (2+ dots with optional spaces) → a single
     ellipsis token `…` → replaced by ", " (comma) or kept as a single period
     depending on setting. **Default for engines without an ellipsis token: a
     single `.`** preceded by a space-safe rule: `"kata..."` → `"kata."`
     (one sentence end, no extra dots). Because the user reported the model
     stops at the first dot, we ensure the sentence continues: use a comma
     `"kata, "` when followed by more text in the same paragraph, and a
     period when the ellipsis ends the paragraph.
   - `!!`, `!!!`, `??`, `!?`, `?!` repeated → the strongest one (`!` for
     exclamation, `?` for question, `!?` → `?`).
   - Multiple commas/semicolons/colons in a row → one.
   - Leading punctuation in a sentence chunk (leftover `.`) is dropped.
3. **Symbol handling**
   - Map spoken symbols: `&` → language-specific ("dan" for id, "and" for en),
     `%` → "persen"/"percent", `°` → "derajat", `+` → "plus", `=` → "sama
     dengan", `×` → "kali", `→` → "menjadi".
   - Drop decorative symbols: `~`, `•`, `★`, `☆`, `♪`, `♫`, `※`, `◆`, `■`,
     `□`, `▲`, `▼`, brackets `[]{}()<>` → space (currently only `<` `>` are
     stripped by the tag logic), `_`, backtick.
   - Full-width punctuation (`！？，。：；（）`) normalized to ASCII.
   - Emoji (non-ASCII symbol ranges) removed.
   - Keep `-` only between alphanumerics; a `-` surrounded by spaces is
     dropped; `--`/`---` → space or comma.
   - `/`, `\`, `|` → space (or "atau" when between words? No: just space,
     keep simple and predictable).
   - Quotation marks: curly → ASCII (existing); double quotes remain because
     engines ignore them.
4. **Numbers (optional, configurable)**
   - Default: keep digits as-is but normalize grouping: `1.000.000` stays,
     `1,000,000` stays, thousands separators are not split into sentences
     (they are not `.`-terminated anyway). Decimal comma/point stays.
   - Normalize common abbreviations: `Rp` → "rupiah", `$` → "dolar",
     `%` → "persen"/"percent".
   - Time `12:30` → "12:30" (colon is preserved; phonemizer keeps colon).
   - A setting `speech_normalize_numbers` (default off) can spell out numbers
     later; out of scope for the first cut, but the module leaves a hook.
5. **Abbreviation protection for sentence splitting**
   - `split_sentences` must not split after abbreviations: `Mr.`, `Mrs.`,
     `Dr.`, `Prof.`, `St.`, `vs.`, `etc.`, `e.g.`, `i.e.`, `No.`, `Vol.`,
     initials `A.` + next capital, and decimals (`3.14`).
   - Ellipsis is already collapsed in step 2, so no `...` reaches the splitter.
6. **Paragraph boundaries**
   - Input text already arrives per paragraph (segments), so no blank-line
     handling is needed inside the normalizer; double spaces inside a
     paragraph collapse.

### Where it plugs in

- `engine/audio.rs`: `text_to_sentences(raw)` → `split_sentences(&speech_text::normalize_for_speech(raw, detect_lang(raw)))`.
  Both Piper (`piper.rs:238`) and Supertonic (`supertonic.rs:563`) use this
  function, so one change covers every engine.
- `engine/audio.rs::split_sentences`: abbreviation-aware splitting,
  punctuation repetition tolerant, drops chunks without any alphanumeric
  character (fixes the lone "." chunk bug).
- `engine/audio.rs::ensure_terminal`: unchanged (adds `.` only when missing).
- `engine/supertonic.rs::preprocess_text`: keeps its `<lang>` wrapper and
  quote/bracket mapping, but must be called **after** speech normalization
  (already the case because `synth` splits first via `text_to_sentences`).
- `engine/phonemize.rs::tokenize`: treat `…` as `.`, ignore other symbols
  (already drops them), so the fallback phonemizer stays consistent.

### Tests (Rust, pure, no network)

`speech_text` unit tests:
- `"Halo..."` → one sentence ending with `.` (no lone-dot chunks),
  `"Halo... apa kabar?"` → two sentences, first ends with `,` or `.` and the
  words stay together.
- `"Apa ini.. benar?"`, `"Wow!!!"`, `"Serius!? Ya."`, `"Hmm...."`,
  `"A . . . B"` (spaced dots).
- Symbols: `"Halo ~ dunia ★"` → `"Halo dunia"`, full-width `"！？"` → `"!?"`,
  emoji removed, `&` → `"dan"` (id) / `"and"` (en), `%` → `"persen"`/`"percent"`.
- Abbreviations: `"Mr. Smith pergi."` → one sentence (no split after Mr.),
  `"3.14 adalah pi."` → one sentence.
- Numbers: `"Rp 10.000, 99,99%"` stays intact for the engine.
- Existing audio tests still pass (normalize_text behavior preserved).

Frontend: no changes needed for normalization (it happens at synthesis time).

Optional UI: a "Speech normalization" entry in Settings showing a small preview
box ("Test text" → normalized output) if the user wants to see what the engine
reads. Could be part of a later milestone.

## Milestones

1. (done) Volume collapse in BookView: persisted expanded map
   (`src/lib/volumeCollapse.ts`), accessible toggle with `aria-expanded`,
   node tests for the default rules.
2. (done) `speech_text.rs`: normalization (ellipsis, repeated punctuation,
   symbols, entities, full-width punctuation, zero-width chars) with language
   aware replacements, abbreviation/decimal aware `split_sentences`, empty
   chunks dropped, wired into `audio::text_to_sentences` for every engine.
3. (pending) UI polish: settings preview of the normalized text (optional),
   and `lips::tts` logs including the normalized text length.
