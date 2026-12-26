# Lips — Audiobook TTS Generator (v1.3)

Rencana komprehensif. Stack: Tauri 2 + Vue 3 (Vite), SQLite lokal, inference Rust native, target utama mobile Android, siap eskalasi ke desktop.

Referensi UX: marmalade-tts-android (Kotlin/Compose) — logic & flow diambil, stack diganti.

## 1. Ringkasan

Aplikasi untuk mengubah chapter novel menjadi audiobook.

Alur inti:

1. Pengguna menempel teks (paste) atau mengimpor file `.txt`.
2. Aplikasi memecah teks menjadi paragraf, lalu kalimat.
3. TTS dijalankan per paragraf, berurutan, langsung diputar (streaming).
4. Hasil disimpan per paragraf sebagai file audio + baris metadata di SQLite.
5. Chapter bisa didengarkan ulang, dilanjutkan dari paragraf terakhir, atau diekspor.

Buku = kumpulan chapter. Chapter = kumpulan segmen. Segmen = satu paragraf audio.

## 2. Keputusan Final (hasil konfirmasi)

| # | Pertanyaan | Jawaban |
|---|---|---|
| 1 | Target OS | **Mobile (Android) dulu**, arsitektur tetap 100% Tauri 2 sehingga desktop (Windows/macOS/Linux) tinggal build target yang sama |
| 2 | Format input | **Paste text langsung** + **file `.txt`** |
| 3 | Engine TTS | **Rust native** (in-process ONNX Runtime / Rust runtime, tanpa subprocess Python) |
| 4 | Bahasa | **Indonesia dan Inggris** |
| 5 | Visual | **Samakan** dengan marmalade-tts-android (tema orange marmalade, Material 3 feel, light/dark) |
| 6 | Sumber model | **Download saat runtime** lewat setup/welcome screen (bukan dibundel di app) |
| 7 | Distribusi | **Dirilis sebagai OSS, non-komersial** |
| 8 | Engine default | **Piper**, bisa diganti ke **Kokoro** oleh user |
| 9 | Android min SDK | **API 26** (Android 8.0) |
| 10 | Scope MVP | Paste/TXT → split → generate → play → resume (tanpa export/background service) |
| 11 | Urutan build | Desktop dulu (M0–M1), lalu Android setelah ONNX Runtime Android tersedia |

## 3. Implikasi "Mobile dulu, mobile Tauri"

Ini keputusan arsitektur paling penting, karena Tauri 2 di Android/iOS tidak mendukung sidecar/subprocess.

- Semua engine TTS berjalan **in-process di Rust**, di dalam library Tauri yang sama.
- Kode engine di-compile ke dalam binary Rust (crate per adapter), model diunduh runtime ke storage aplikasi.
- ONNX Runtime di-link statis untuk Android (arm64-v8a) dan desktop.
- UI tetap Vue 3 SPA yang sama di semua platform; perbedaan platform hanya pada folder path dan plugin native.

Dampak:

| Aspek | Desktop | Android |
|---|---|---|
| Engine | Rust native (ort) | Rust native (ort, statis) |
| Model storage | AppData dir | App private files dir |
| Audio playback | Web Audio / HTML5 audio | Webview audio (WebKit) atau native TTS audio track |
| Export | Tulis file ke folder pilihan user | Tulis ke app storage + share sheet / SAF |
| DB | SQLite (tauri-plugin-sql, sqlite-bundled) | SQLite (tauri-plugin-sql, sqlite-bundled) |
| Permintaan permission | Tidak perlu | Storage read (TXT), notification (foreground generate) |

Catatan teknis:

- `tauri-plugin-sql` mendukung Android & iOS (sqlx/sqlx-sqlite). Untuk produk final, DB juga bisa dipakai langsung dari Rust dengan `rusqlite` jika ingin lebih ringkas dan menghindari IPC bolak-balik; `tauri-plugin-sql` dipakai untuk fase awal.
- Android build butuh Rust target `aarch64-linux-android`, NDK, dan ONNX Runtime static library untuk ABI tersebut.
- Background generate saat layar mati: gunakan foreground service atau Tauri mobile plugin; fase 2 jika belum ada.

## 4. Stack

| Area | Pilihan | Alasan |
|---|---|---|
| Shell | Tauri 2 (stable 2.13.x) | Satu codebase mobile + desktop |
| Frontend | **Vue 3** (stable 3.5.x; 3.6 masih rc) + Vite 8 + TypeScript | Framework ringan tanpa layer SSR yang tidak dibutuhkan app lokal |
| Routing | Vue Router 5 | SPA routing file-based diganti route eksplisit |
| UI | Tailwind + shadcn-vue (Reka UI), ikon Lucide | Cepat, konsisten, mudah ditiru dari referensi |
| State | Pinia + TanStack Query (untuk data Tauri) | Player/queue di store, data DB lewat query |
| DB | SQLite via `tauri-plugin-sql` (feature `sqlite-bundled`) | Lokal, jalan di mobile |
| Migrasi | Array migrasi di config plugin SQL | Versioned, otomatis saat init |
| TTS inference | **Rust native**: crate `ort` (ONNX Runtime) per adapter | Tanpa Python/subprocess, jalan di mobile |
| Audio | Web Audio / HTML5 Audio + antrian segmen | Cukup untuk MVP; native player bila perlu gapless |
| Target | Android arm64 dulu, lalu Windows/macOS/Linux | Sesuai keputusan |

Catatan pemilihan Vue langsung: karena desktop maupun mobile keduanya menjalankan SPA di webview Tauri, Nuxt (SSR, Nitro server, auto-import, file-based routing) tidak memberi keuntungan di produk ini. Vue + Vite lebih kecil, lebih cepat start, dan lebih mudah di-debug di dalam Tauri.

## 5. Arsitektur

```
┌─────────────────────────────────────────────────────────┐
│ Vue 3 SPA (webview, Vite build)                           │
│  views: Library / Chapter / Player / Models / Settings    │
│  Pinia: player, queue, generation                         │
└───────────────┬─────────────────────────────────────────┘
                │ invoke() / listen()          (IPC)
┌───────────────▼─────────────────────────────────────────┐
│ Rust core (Tauri lib, juga entry point mobile)          │
│  db        - SQLite (tauri-plugin-sql / rusqlite)        │
│  storage   - file audio, exports                         │
│  engine    - trait TtsEngine, registry, loader model     │
│  jobs      - antrian generate, retry, progress events    │
└───────────────┬─────────────────────────────────────────┘
                │ in-process (function call)
┌───────────────▼─────────────────────────────────────────┐
│ Engine adapters (Rust)                                   │
│  piper   (VITS ONNX)      - id_ID, en_US, ...            │
│  kokoro  (Kokoro-82M ONNX) - en, (id belum native)       │
│  pocket  (Pocket ONNX)     - en, (id belum ada)          │
└──────────────────────────────────────────────────────────┘
```

### 5.1 Trait engine (Rust)

```rust
pub trait TtsEngine: Send + Sync {
    fn id(&self) -> &str;
    fn languages(&self) -> Vec<&'static str>;
    fn voices(&self) -> Vec<VoiceInfo>;
    fn synth(&self, req: SynthRequest) -> Result<SynthResult, EngineError>;
}

pub struct SynthRequest {
    pub text: String,
    pub voice_id: String,
    pub speed: f32,
    pub out_path: PathBuf,
}

pub struct SynthResult {
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub out_path: PathBuf,
}
```

- Adapter didaftarkan di `EngineRegistry`.
- `engine.json` manifest di folder model (per engine) menjelaskan nama, bahasa, daftar voice, file model, dan `family` (`piper` | `kokoro` | `pocket`).
- Menambah model baru = menambah adapter Rust + entri manifest; UI tidak berubah.

### 5.2 Adapter, bahasa Indonesia & Inggris

| Adapter | Inggris | Indonesia | Catatan |
|---|---|---|---|
| **Piper** (VITS ONNX) | Banyak voice `en_US` / `en_GB` (mis. `en_US-lessac-medium`) | `id_ID-news_tts-medium` (satu voice, 22.050 Hz, ~63 MB, lisensi CC BY-NC-SA 4.0 — perlu diperhatikan untuk distribusi) | Paling luas bahasa, cocok default untuk Indonesia |
| **Kokoro-82M** (ONNX) | Sangat baik, banyak voice | Belum ada voice native Indonesia | Pakai untuk Inggris, atau espeak fallback |
| **Pocket TTS** (ONNX) | Bagus, streaming 80 ms | Belum ada checkpoint Indonesia resmi | Opsional, ringan CPU |

Aturan pemilihan (engine routing):
- Teks dideteksi bahasanya (heuristik stopword id/en).
- Indonesia → Piper `id_ID`.
- Inggris → Piper `en_US` atau Kokoro `en_US` (user bisa pilih default per bahasa).
- Satu model tidak harus support semua bahasa: manifest punya field `languages`, UI menampilkan engine yang cocok untuk bahasa chapter.

Sumber model: Hugging Face (`rhasspy/piper-voices`, `onnx-community/Kokoro-82M-v1.0-ONNX`, `lineofflight/pocket-tts-onnx` dkk).

## 6. Struktur Project

Layout standar Tauri: frontend di root project, backend Rust di `src-tauri/`.

```
Lips/
  src/                  Vue 3 SPA source (Vite)
  public/
  index.html
  package.json          script frontend + tauri CLI
  vite.config.ts        dev server port 1420, outDir dist
  src-tauri/            Rust core (commands, db, engine adapters, storage)
    tauri.conf.json     frontendDist: "../dist"
    src/engine/         trait + piper.rs + kokoro.rs (+ pocket.rs)
  docs/                  PLAN.md, schema, engine contract
  models/               (runtime, di app data dir, bukan di repo)
```

Kenapa begini: Tauri CLI mencari `tauri.conf.json` di `src-tauri/` relatif terhadap folder tempat perintah dijalankan, dan `frontendDist` relatif terhadap `src-tauri/`. `pnpm tauri dev` dijalankan dari root project (folder yang berisi `package.json` dan `src-tauri/`).

Struktur Vue:

```
src/
  main.ts              createApp + router + pinia
  App.vue              shell: bottom nav (mobile) / sidebar (desktop)
  router/index.ts
  views/
    LibraryView.vue       Daftar buku
    BookView.vue          Daftar chapter
    ChapterView.vue       Editor teks, daftar segmen, tombol generate
    PlayerView.vue        Full player
    ModelsView.vue        Engine & voice manager
    SettingsView.vue
  components/
    import/              PasteTextSheet, ImportTxtButton
    player/              MiniPlayer, SegmentList, SpeedControl
    models/              EngineCard, VoicePicker, DownloadProgress
    common/
  stores/               player.ts, generation.ts, library.ts
  composables/          useDb.ts, useEngine.ts, useAudioQueue.ts
  lib/                   tauri.ts, text.ts (chunking), format.ts
```

## 7. Skema Database (SQLite)

```sql
-- 1. Buku
CREATE TABLE books (
  id          TEXT PRIMARY KEY,
  title       TEXT NOT NULL,
  author      TEXT,
  cover_path  TEXT,
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL
);

-- 2. Chapter
CREATE TABLE chapters (
  id         TEXT PRIMARY KEY,
  book_id    TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  idx        INTEGER NOT NULL,
  title      TEXT NOT NULL DEFAULT 'Untitled',
  raw_text   TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  UNIQUE (book_id, idx)
);

-- 3. Segmen = satu paragraf yang dibacakan
CREATE TABLE segments (
  id          TEXT PRIMARY KEY,
  chapter_id  TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  idx         INTEGER NOT NULL,
  text        TEXT NOT NULL,
  status      TEXT NOT NULL DEFAULT 'pending',  -- pending|queued|generating|done|error|skipped
  audio_path  TEXT,
  duration_ms INTEGER,
  engine_id   TEXT,
  voice_id    TEXT,
  speed       REAL NOT NULL DEFAULT 1.0,
  error_msg   TEXT,
  updated_at  INTEGER NOT NULL,
  UNIQUE (chapter_id, idx)
);

-- 4. Engine (model TTS yang terpasang)
CREATE TABLE engines (
  id           TEXT PRIMARY KEY,         -- 'piper-id_ID-news_tts-medium'
  name         TEXT NOT NULL,
  family       TEXT NOT NULL,            -- piper|kokoro|pocket
  languages    TEXT NOT NULL DEFAULT '[]', -- JSON array ISO codes
  model_dir    TEXT NOT NULL,
  installed_at INTEGER,
  is_default   INTEGER NOT NULL DEFAULT 0
);

-- 5. Voice per engine
CREATE TABLE voices (
  id        TEXT PRIMARY KEY,            -- 'piper-id_ID-news_tts-medium/speaker_0'
  engine_id TEXT NOT NULL REFERENCES engines(id) ON DELETE CASCADE,
  name      TEXT NOT NULL,
  language  TEXT NOT NULL,
  gender    TEXT,
  sample_path TEXT,
  meta      TEXT
);

-- 6. Preferensi
CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- 7. Job
CREATE TABLE jobs (
  id         TEXT PRIMARY KEY,
  chapter_id TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  status     TEXT NOT NULL,             -- running|paused|done|cancelled|error
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  progress   INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_segments_chapter ON segments(chapter_id, idx);
CREATE INDEX idx_chapters_book ON chapters(book_id, idx);
```

- Timestamp Unix ms.
- `audio_path` relatif: `audio/<chapter_id>/<segment_idx>.wav`.
- Status segmen = source of truth untuk resume: lanjut dari segmen pertama yang bukan `done`.

## 8. Kontrak Manifest Engine

`engine.json` di folder model:

```json
{
  "id": "piper-id_ID-news_tts-medium",
  "name": "Piper Indonesian (news_tts)",
  "family": "piper",
  "languages": ["id"],
  "voices": [
    { "id": "speaker_0", "name": "Default", "language": "id", "gender": null }
  ],
  "sample_rate": 22050,
  "files": {
    "model": "id_ID-news_tts-medium.onnx",
    "config": "id_ID-news_tts-medium.onnx.json"
  },
  "options": { "speed": true }
}
```

Folder engine:

```
engines/
  piper-id_ID-news_tts-medium/
    engine.json
    id_ID-news_tts-medium.onnx
    id_ID-news_tts-medium.onnx.json
```

## 9. Pipeline Generate

1. Chapter disimpan → `splitParagraphs(raw_text)` → baris `segments` (status pending).
   - Split pada baris kosong, gabung baris pendek, jaga dialog yang berdiri sendiri.
   - Paragraf > ~600 karakter dipecah per kalimat.
2. User menekan Generate / Play di chapter.
3. Rust membuat `job` dan antrian FIFO segmen `pending`.
4. Untuk setiap segmen: status `generating` → `engine.synth()` → file WAV → update `audio_path`, `duration_ms`, status `done` → emit event `segment:done`.
5. UI menampilkan progress (n/N) dan daftar segmen.
6. Player bisa memutar segmen `done` sambil generate (generate-ahead 2-3 segmen).
7. Pause = job `paused`; resume = lanjut dari segmen pertama non-done.
8. Error = status `error` + tombol retry per segmen.

## 10. Desain UI/UX (samakan dengan marmalade-tts-android)

### 10.1 Identitas visual
- Accent **orange marmalade** (`#F5A623`-ish) di atas permukaan netral hangat.
- Material 3 feel: radius besar, kartu lembut, bottom navigation (4 tab: Library, Player, Models, Settings).
- Light & dark theme; tipografi humanis; ikon Lucide (pengganti material icons).
- Mascot opsional (seperti marmalade) — fase 2.

### 10.2 Navigasi mobile
- Bottom nav: **Library · Player · Models · Settings**.
- Stack push: Library → Book → Chapter → Player.

### 10.3 Library
- Grid/daftar card buku: cover, judul, author, jumlah chapter, progress total (%).
- Tombol "+ Import": dua opsi — **Paste text** dan **Import .txt**.
- Pencarian.

### 10.4 Import Chapter
- Sheet besar: judul chapter, textarea untuk paste.
- Import `.txt`: baca file, tampilkan preview, opsi deteksi bab dari pola "Chapter 1" / "Bab 1".
- Tombol "Split preview" menampilkan hasil pemecahan paragraf sebelum disimpan.

### 10.5 Chapter Workspace
- Header: judul, engine+voice aktif, tombol Generate, Pause, Stop, Export.
- Daftar segmen: nomor, teks (truncate), status chip, durasi, tombol play/retry.
- Segmen yang sedang diputar disorot dan auto-scroll.
- Progress bar global ("3/120 paragraf, ~12 menit audio").

### 10.6 Player (mini + full)
- Mini di bawah: play/pause, prev/next paragraf, seek bar, speed, voice.
- Full: teks paragraf yang sedang dibaca, waveform, sleep timer, auto-lanjut chapter.
- Speed via playback rate (1.0–2.5×) tanpa regenerate.
- Resume posisi (chapter + segmen + detik) disimpan.

### 10.7 Models Manager
- Kartu engine: nama, bahasa, ukuran, status (Not installed / Downloading / Extracting / Installed / Corrupt), tombol Install / Uninstall / Set default.
- Voice picker per engine dengan tombol preview.
- Tombol "Add engine folder" untuk engine dari luar HF.
- Anggaran memori: hanya 1-2 engine dimuat sekaligus (LRU evict, seperti marmalade).

### 10.8 Settings
- Lokasi folder data.
- Worker paralel (default 1; CPU-bound).
- Autoplay berikutnya saat generate selesai.
- Format ekspor default (WAV / MP3 / M4B).
- Bahasa UI (id/en).

## 11. Storage

```
Android:  /data/data/<bundle-id>/files/   (app private)
Desktop:  %APPDATA%/Lips/ (Windows), ~/.local/share/Lips (Linux), ~/Library/Application Support/Lips (macOS)

  lips.db
  audio/<chapter_id>/<segment_idx>.wav
  exports/<book_title>/chapter_01.m4b
  engines/<engine_id>/...
```

- Audio segmen disimpan WAV (lossless, mudah seek). Ekspor meng-encode ke MP3/M4B dengan chapter marker.
- Export chapter = gabungkan segmen → satu file + metadata chapter + cover.
- Hapus chapter/buku = hapus audio terkait di disk (dilakukan Rust, bukan SQL cascade).

## 12. Ekspor

- Per chapter: MP3/M4B dengan jeda antar paragraf 300–700 ms (setting).
- Per buku: satu M4B dengan chapter marker (fase 2).
- SRT/VTT opsional per segmen (fase 2).
- Di Android: tombol Share setelah export (SAF).

## 13. Non-Functional

- Tombol Play mulai bersuara < 300 ms setelah segmen pertama ada.
- Generate 1 chapter (±5.000 kata) < 5 menit dengan Piper medium di ponsel menengah (target awal; diukur nanti).
- Engine crash/panic tidak menutup UI (catch_unwind + status error).
- Semua lokal: tanpa akun, tanpa telemetri.
- Chapter > 100k karakter tetap responsif (virtual list).

## 14. Milestone

| Fase | Scope | Hasil |
|---|---|---|
| M0 | Scaffold Tauri 2 + Vue 3 + Vite + SQLite, jalan di desktop | App kosong jalan di desktop; Android menyusul setelah ORT Android tersedia |
| M1 | Import paste + TXT, split paragraf, simpan DB, library & chapter list | Text in, segment list out |
| M2 | Adapter Piper Rust (ort) + setup/welcome download model dari HF + Models manager | Generate satu paragraf bahasa Indonesia & Inggris |
| M3 | Antrian generate, progress, resume, error/retry | Generate satu chapter penuh |
| M4 | Player (mini/full), speed, resume posisi, generate-ahead | Dengar sambil generate |
| M5 | Polish UI, settings, share sheet Android, build Android (min SDK 26) | MVP end-to-end di Android |
| M6 | Adapter Kokoro (pilihan user), export MP3/M4B, background generate, per-book M4B | v1.0 |

## 15. Risiko & Mitigasi

| Risiko | Dampak | Mitigasi |
|---|---|---|
| ONNX Runtime cross-compile ke Android (arm64) rumit | Build gagal | Ikuti panduan ort iOS/Android; pin versi ORT; siapkan CI build Android |
| Voice Indonesia terbatas (Piper news_tts saja, lisensi CC BY-NC-SA) | Kualitas & legal | Tampilkan kredit model; user bisa pakai model lain via manifest; riset model Indonesia lain |
| Kokoro/Pocket belum punya bahasa Indonesia | Buyer cuma bisa pakai Inggris untuk itu | Routing otomatis per bahasa ke Piper Indonesia |
| RAM ponsel saat model ONNX dimuat | OOM | Satu engine aktif, drop engine setelah idle, model quantized |
| Piper high quality lambat di mobile | Lama generate | Default medium; setting kualitas |
| Gapless antar segmen di webview | Jeda | Preload 2-3 segmen, overlap fades, atau native player fase 2 |
| Kosakata & ejaan Indonesia | Salah baca | Kamus pronunciation custom (fase 2), normalisasi angka/singkatan sebelum synth |

## 16. Setup & Download Model

Model tidak dibundel. Saat pertama kali jalan (atau dari Models screen) aplikasi menampilkan setup:

1. **Welcome**: pilih bahasa yang sering dibaca (Indonesia, Inggris) → daftar model yang direkomendasikan.
2. **Download**: Piper `id_ID-news_tts-medium` dan `en_US-lessac-medium` dari Hugging Face, progress bar + ukuran + tombol cancel.
3. **Verifikasi**: cek sha256/ukuran file, extract ke `engines/<id>/`.
4. **Siap**: masuk ke Library.

Aturan:

- Default engine = **Piper**. Di Models screen user bisa mengunduh dan memilih **Kokoro** sebagai engine pengganti (per bahasa atau global).
- Offline setelah setup: semua engine sudah di disk.
- Model bisa dihapus dan diunduh ulang kapan saja.
- Kokoro (326 MB fp32, ~92 MB quantized) ditampilkan dengan ukuran dan peringatan RAM sebelum diunduh.

## 17. Lisensi & Distribusi

- Aplikasi dirilis sebagai **OSS non-komersial**.
- Kode aplikasi: lisensi OSS pilihan (rekomendasi MIT atau AGPL-3.0).
- Model tidak ikut repo/distribusi; diunduh user dari sumber aslinya masing-masing:
  - Piper `id_ID-news_tts-medium`: CC BY-NC-SA 4.0 → kredit wajib, non-komersial, share-alike untuk turunan model. Sesuai dengan distribusi non-komersial.
  - Piper `en_*`: lisensi per voice (cek MODEL_CARD masing-masing).
  - Kokoro-82M: Apache-2.0.
- Halaman About/Acknowledgements menampilkan kredit model dan lisensi.

## 18. Pertanyaan Lanjutan

Semua keputusan utama sudah dikunci (lihat §2). Yang tersisa hanya implementasi.

