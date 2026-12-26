# Final plan: background generation & playback (Android)

Status: **RENCANA FINAL — belum dieksekusi.** Dokumen ini adalah desain yang
disepakati setelah investigasi penyebab generate/player berhenti saat layar
mati atau aplikasi di-home-kan. Implementasi mengikuti fase di dokumen ini;
tidak ada perubahan kode pada dokumen ini sendiri.

## 1. Masalah yang harus diselesaikan

| # | Gejala | Penyebab akar |
|---|---|---|
| A | Generate berhenti saat layar mati / pindah aplikasi | Job adalah Tauri command Rust yang di-await JavaScript. Proses aplikasi turun status menjadi cached, lalu dibekukan freezer Android 12+ atau dibunuh low-memory killer/OEM. Tidak ada foreground service yang memaksa OS mempertahankannya. |
| B | Player memutar paragraf aktif sampai habis, lalu diam (tidak lanjut) | Perpindahan paragraf digerakkan JavaScript (`ended` → ganti `src` → `play()` pada satu elemen `<audio>` WebView). WebView yang ter-pause tidak mengeksekusi JavaScript, jadi tidak ada yang memicu paragraf berikutnya. Tidak ada MediaSession, jadi sistem pun tidak memperlakukan aplikasi sebagai pemutar media aktif. |
| C | Download model & ekspor MP3 mengalami hal yang sama | Pola yang sama: loop Rust yang di-await dari JS (download streaming, encode LAME sinkron). |
| D | Spot/resume bisa basi | Spot disimpan interval JavaScript (`persistSpot`, `PlaybackPersistence` 5 detik) — ikut berhenti saat WebView ter-pause dan hilang saat proses mati. |

Fakta kode saat ini (acuan fase):

- `src/stores/generation.ts` — `start()` meng-`await call('generate_chapter', …)` sampai seluruh chapter selesai.
- `src/stores/player.ts` + `src/composables/useAudioQueue.ts` + `MiniPlayer.vue` — satu elemen `<audio>` WebView; `handleEnded()` di JS yang memajukan antrean.
- `src/components/player/PlaybackPersistence.vue` — `setInterval` 5 detik menyimpan `playback_state` ke DB.
- `src/views/ChapterView.vue` — spot per chapter di `localStorage` + interval `persistSpot` 2 detik.
- `AndroidManifest.xml` (hasil `tauri android init`) — saat ini hanya `INTERNET` + `WAKE_LOCK`; tidak ada service sama sekali. `MainActivity.kt` polos.
- `src-tauri/gen/` digenerate ulang oleh CI (`pnpm tauri android init --ci`) dan gitignored — **kode Kotlin yang ditaruh di `gen/android/` akan hilang**. Service Android karena itu tidak boleh tinggal di `gen/`.

## 2. Keputusan desain (terkunci)

1. **Foreground service tipe `mediaPlayback`** adalah fondasi. Bukan
   `mediaProcessing` (timeout Android 15 ±6 jam/24 jam — tidak cocok untuk
   generate buku panjang), bukan WorkManager saja (tetap tunduk freeze).
2. **Semua pekerjaan panjang dilepas dari `invoke` yang di-await**:
   generate, download engine, ekspor. JS memicu (`start_*` mengembalikan
   job id segera), Rust menjalankan loop di task mandiri, progres lewat
   event yang sudah ada (`segment-progress`, `chapter-job-done`,
   `engine-download-progress`, `engine-installed`). Status akhir selalu
   bisa ditanyakan ulang dari DB — karena itu event yang hilang saat
   WebView ter-pause tidak menjadi masalah.
3. **Antrean player dipindah ke native (Media3/ExoPlayer)** di Android.
   Perpindahan track terjadi di kode native, bukan JavaScript. Desktop
   tetap memakai `<audio>` WebView yang ada (abstraksi backend player).
4. **Spot/resume pindah ke database** (migrasi v6), ditulis dari jalur
   yang tidak bergantung pada timer JavaScript: event track berubah dari
   native player + timer native di service. `localStorage` hanya cache.
5. **Tidak ada build Rust/Android lokal.** Semua verifikasi lewat GitHub
   Actions (workflow yang sudah ada) dan APK signed per rilis.
6. **Min SDK tetap 26.** Foreground service dan MediaSession tersedia
   sejak API 26, jadi target ini tidak berubah.

## 3. Arsitektur target

```
WebView (Vue)
  │  trigger saja (fire-and-forget)        ▲ events (progress, state)
  ▼                                          │
Rust core ── detached jobs (tokio spawn) ────┘
  │  generate / download / export loop        │
  │  appendGenerated(track) ──────────────┐   │
  ▼                                       ▼   │
Plugin lips-media (managed state)      DB SQLite (jobs, segments,
  │  JNI / Tauri command bridge         playback_state, chapter_spots)
  ▼
Android: LipsMediaService (MediaSessionService + Media3)
  ├─ startForeground(mediaPlayback)      → proses tidak dibekukan
  ├─ ExoPlayer queue                     → lanjut track di native
  ├─ AudioFocus handling                 → duck/pause saat telepon/alarm
  ├─ WakeLock parsial (saat aktif saja)  → CPU jalan saat layar mati
  └─ notifikasi progres                  → pengguna tahu kenapa ada
```

Pola plugin: crate plugin Tauri baru `lips-media` (bukan file di
`gen/android/`), berisi:

- `src/lib.rs` — registrasi plugin, managed state (handle ke service),
  command untuk JS dan API Rust-side untuk generation completion.
- `android/` — library Android (`build.gradle.kts` dengan dependensi
  Media3), `LipsMediaService.kt`, `AndroidManifest.xml` library yang
  mendeklarasikan service + permission. Manifest library digabung Gradle
  otomatis, jadi deklarasi service/permission **bertahan** terhadap
  `tauri android init` ulang di CI. Inilah alasan pola plugin dipilih
  daripada menaruh Kotlin di `gen/` atau mem-patch manifest di workflow
  (cara patch workflow tetap dipakai hanya untuk `keystore.properties`
  signing yang memang sudah ada).

Di desktop, plugin ini no-op (command mengembalikan sukses tanpa efek),
sama seperti pola permission mobile yang sudah ada
(`capabilities/mobile.json`).

## 4. Fase implementasi

### Fase 1 — Fondasi latar belakang (generate/download/export tidak lagi mati)

1. **Plugin `lips-media` + service**
   - `LipsMediaService : Service` (belum MediaSession penuh — cukup
     `startForeground` + notifikasi + WakeLock pada fase ini).
   - API plugin: `media_start(text)`, `media_stop()`, `media_set_text(text)`,
     `media_acquire_wake_lock()`, `media_release_wake_lock()`.
   - Permission manifest (library plugin): `FOREGROUND_SERVICE`,
     `FOREGROUND_SERVICE_MEDIA_PLAYBACK`, `POST_NOTIFICATIONS`;
     service dideklarasikan dengan `android:foregroundServiceType="mediaPlayback"`.
   - `startForeground` dipanggil dengan tipe eksplisit pada API 29+,
     fallback tanpa tipe pada API 26–28.
2. **Izin notifikasi (API 33+)**
   - Minta `POST_NOTIFICATIONS` saat pengguna pertama kali menekan
     Generate/Play (konteks foreground, bukan saat aplikasi dibuka).
   - Jika ditolak: service tetap jalan (notifikasi disembunyikan
     sistem), UI menampilkan penjelasannya di Settings. Tidak ada jalan
     buntu.
3. **Refactor Rust: detached jobs**
   - `generate_chapter`: spawn task; command langsung return job id.
     State job di `GenerationGate` + baris `jobs` yang sudah ada.
     Command baru `get_generation_status(chapter_id)` untuk resync.
   - `download_engine`: sama — spawn, return segera; kegagalan lewat
     `engine-download-failed` yang sudah ada.
   - `export_chapter_audio`/`export_book_audio`: pindah ke spawn dengan
     event hasil (`export-done` + path), bukan return nilai sinkron.
   - Menangkap hasil generate selesai di Rust: panggil
     `media_append_track(...)` pada plugin state (antrean native) —
     jalur ini **tidak** lewat JavaScript (fondasi Fase 2).
4. **Frontend**
   - `generation.start()`: panggil trigger, jangan await hasil akhir;
     `running` diturunkan dari event + `get_generation_status`.
   - Listener `visibilitychange` → saat kembali terlihat, resync:
     muat ulang status segmen, status job, dan state player dari backend.
   - Tombol Stop tetap memanggil stop yang sudah ada.
5. **WakeLock**: dipegang hanya selama job/playback aktif; dilepas pada
   pause/stop/selesai. Bukan wakelock permanen.

Hasil Fase 1: generate, download, dan ekspor berjalan sampai selesai
dengan layar mati/home, dengan notifikasi progres. Player WebView
dipertahankan sementara (masih belum lanjut track — itu Fase 2).

### Fase 2 — Pemutar native Media3 (player lanjut saat layar mati)

1. **Media3 di plugin**: dependensi `media3-exoplayer`,
   `media3-session` pada `android/build.gradle.kts` milik plugin.
2. **`LipsMediaService : MediaSessionService`**:
   - Satu `ExoPlayer` dengan `AudioAttributes` (usage media) dan
     `handleAudioFocus = true` → pause/duck otomatis untuk telepon,
     alarm, aplikasi media lain.
   - Notifikasi media dari `MediaSessionService` (default provider),
     atau kustom bila perlu judul chapter.
   - Kontrol lock screen, Bluetooth/headset, dan media button ditangani
     MediaSession tanpa kode tambahan.
3. **API player plugin** (JS dan Rust berbagi jalur yang sama):
   `media_set_queue(tracks)`, `media_append_track(track)`,
   `media_play()`, `media_pause()`, `media_seek_to(ms)`,
   `media_set_speed(x)`, `media_get_state()`.
   Track = `{ id, filePath, title, durationMs }`.
4. **Abstraksi backend player di frontend**
   - `PlayerBackend` interface: implementasi Web (`<audio>`, desktop,
     sama seperti hari ini) dan Native (Android, via plugin).
   - Pemilihan otomatis berdasar platform Tauri; store publik
     (`player.ts`) tidak berubah API-nya untuk pemanggil
     (ChapterView/PlayerView/MiniPlayer tetap memakai store yang sama).
   - `MiniPlayer`/seek bar pada Android membaca state dari event native
     (`media-state-changed`, dikirim berkala ±250 ms oleh service saat
     playing) dan `media_get_state()` saat halaman menjadi visible.
   - Speed tilt memanggil `media_set_speed` (pitch dipertahankan
     ExoPlayer secara default).
5. **Antrean append dari Rust**: completion hook generate di Fase 1.3
   mengisi implementasinya di fase ini — segmen yang baru dibuat masuk
   antrean native tanpa melibatkan JS sama sekali. Inilah yang
   menyelesaikan skenario "generate berjalan sambil diputar layar mati".

Hasil Fase 2: player maju paragraf demi paragraf dengan layar mati;
kontrol lock screen/headset berfungsi; audio focus benar.

### Fase 3 — Spot & resume berbasis DB

1. **Migrasi v6**: tabel `chapter_spots (chapter_id PK, segment_id, idx,
   position_ms, speed, updated_at)`. `playback_state` yang ada tetap
   untuk state global terakhir (resume lintas sesi), spot per chapter
   menjadi sumber kebenaran per chapter.
2. **Command**: `get_chapter_spot(chapter_id)`, `save_chapter_spot(...)`,
   `clear_chapter_spot(chapter_id)` (bentuk seperti spots frontend
   sekarang, termasuk penyesuaian saat segmen diedit/dihapus/digen ulang).
3. **Penulis spot**:
   - Dari native player: handler service menulis spot pada setiap
     transisi track dan timer native 5 detik (selama playing).
   - Dari Rust: saat generate selesai per segmen tidak perlu menulis
     spot (itu domain playback); yang menulis adalah player.
4. **Frontend**: `lib/spots.ts` membaca/menulis lewat command DB
   (cache lokal opsional hanya untuk keterbacaan sinkron saat render;
   sumber kebenaran = DB). `PlaybackPersistence.vue` dihapus atau
   menjadi lapisan tipis yang hanya merestore speed saat start.
5. **Resume saat dibuka**: ChapterView memuat spot dari DB; alur
   Resume/restart-confirmation yang ada tidak berubah perilakunya.

Hasil Fase 3: posisi terakhir selamat dari process death, force-stop
(sesuai batas OS), dan tampilan dim tetap konsisten antar sesi.

### Fase 4 — Ketahanan & petunjuk OEM

1. **Banner resume setelah mati**: saat start, bila ada baris `jobs`
   berstatus `running`/`paused` yang segmennya belum selesai, tampilkan
   banner "Generate was interrupted — Resume" di Library/Chapter
   (memakai status job yang sudah ada; tanpa WorkManager dulu).
2. **Settings**:
   - Penjelasan + pintasan ke *battery optimization* untuk Lips
     (`ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`).
   - Petunjuk teks untuk OEM: Xiaomi/HyperOS, Oppo, Vivo, Samsung
     (autostart / kunci di recent apps) — cukup teks dan tombol membuka
     pengaturan sistem umum; intent spesifik OEM rapuh dan tidak
     diandalkan.
3. **Izin notifikasi ulang**: bila izin ditolak, Settings menyediakan
   jalur membuka pengaturan notifikasi aplikasi.
4. **Batas waktu foreground service**: `mediaPlayback` tidak kena
   timeout `mediaProcessing`; tetap perlu *stop* eksplisit saat idle
   supaya tidak menguras baterai (service berhenti saat antrean habis
   dan tidak ada job aktif).

### (Opsional, sesudah Fase 4) WorkManager

Hanya bila Fase 1–4 terbukti kurang di perangkat nyata: worker
expedited yang memanggil plugin untuk me-resume job yang tertunda,
dengan constraint baterai. Dicatat sebagai opsi lanjutan, bukan bagian
dari rencana inti — kompleksitasnya (worker Kotlin memanggil jalur Rust)
baru layak bila data lapangan menunjukkan perlu.

## 5. Perubahan per area (estimasi file)

| Area | Perubahan |
|---|---|
| `src-tauri/Cargo.toml` | dependensi plugin `lips-media` (path), `media3` hanya level Gradle plugin |
| `src-tauri/plugins/lips-media/` (baru) | `src/lib.rs` (command + API Rust), `android/` (service Kotlin, manifest library, `build.gradle.kts` Media3), `permissions/` (capability `media:default`) |
| `src-tauri/src/lib.rs` | registrasi plugin (semua platform; no-op di desktop) |
| `src-tauri/src/engine_commands.rs` | generate/download/export → detached spawn + `get_generation_status`; completion hook memanggil plugin append |
| `src-tauri/src/commands.rs` | migrasi v6 `chapter_spots` + command spot |
| `src-tauri/migrations/v6.sql` (baru) | tabel `chapter_spots` |
| `src/lib/spots.ts` | baca/tulis via command DB (bukan localStorage sebagai sumber kebenaran) |
| `src/stores/generation.ts` | trigger detached + resync on visible + status query |
| `src/stores/player.ts` | backend abstraction (Web vs Native), state dari event native |
| `src/composables/useAudioQueue.ts` | hanya dipakai backend Web (desktop) |
| `src/components/player/MiniPlayer.vue`, `PlaybackPersistence.vue` | MiniPlayer membaca state native di Android; Persistence dihapus/diganti jalur DB+native |
| `src/views/SettingsView.vue` | bagian baterai/notifikasi/autostart OEM |
| `src-tauri/capabilities/mobile.json` | tambah permission plugin media |
| `.github/workflows/build-apk.yml` | tidak berubah besar: plugin ikut ter-build oleh `tauri android build`; pastikan langkah signing yang ada tetap sebelum build |
| `docs/android.md` | perbarui: service, izin, cara kerja background |

## 6. Risiko & mitigasi

| Risiko | Mitigasi |
|---|---|
| FGS tidak bisa dimulai dari background (Android 12+) | Service selalu dimulai dari aksi pengguna di foreground (tap Generate/Play) |
| Izin notifikasi ditolak (Android 13+) | Service tetap jalan; UI menjelaskan; jalan pintas ke pengaturan |
| Timeout foreground service `mediaProcessing` (Android 15) | Pakai tipe `mediaPlayback`, bukan `mediaProcessing` |
| OEM membunuh proses walau ada FGS | Pengecualian battery optimization + petunjuk autostart; resume banner sebagai jaring pengaman terakhir |
| Baterai terkuras WakeLock | WakeLock hanya selama job/play aktif; lepas saat pause/stop/selesai; service stop saat idle |
| Event JS hilang saat WebView ter-pause | Status selalu bisa ditanyakan ulang dari DB (`get_generation_status`, `media_get_state`) |
| Regresi desktop | Backend player Web dipertahankan; plugin no-op di desktop; `cargo test` + build desktop CI tetap hijau |
| Kebijakan Play Store soal FGS | Bila kelak ke Play: deklarasikan tipe `mediaPlayback` di Play Console (video demo mungkin diminta) |
| Plugin di `gen/` hilang saat init | Semua kode Android tinggal di crate plugin, bukan `gen/` |

## 7. Kriteria selesai (acceptance) — diuji di perangkat nyata

1. Generate chapter 120 paragraf sampai selesai dengan layar mati
   (±10 menit), notifikasi progres bergerak, tanpa membuka aplikasi.
2. Dari posisi paragraf ke-3 chapter yang sedang di-generate, tekan
   play lalu kunci layar: playback lanjut ke paragraf 4, 5, 6, …
   (termasuk yang baru selesai dibuat) tanpa membuka aplikasi.
3. Kontrol lock screen (play/pause/next/prev) dan tombol headset berfungsi.
4. Panggilan masuk saat playback: audio ter-pause/duck sesuai fokus
   audio, lalu kembali sesuai perilaku ExoPlayer.
5. Home selama 2 menit (tanpa swipe recents): kedua pekerjaan di atas
   tidak hilang; kembali ke aplikasi menampilkan state terkini.
6. Swipe dari recents (proses mati): buka lagi → banner resume muncul,
   chapter membuka di spot paragraf terakhir yang dimainkan (dimmed
   di belakangnya), Resume melanjutkan dari posisi ms yang sama.
7. Download model 400 MB dan ekspor MP3 selesai dengan layar mati.
8. Desktop: generate, playback, speed, resume, dan ekspor tidak berubah.

## 8. Urutan PR yang disarankan

1. **PR-1 (Fase 1)**: plugin `lips-media` (service + wakelock +
   notifikasi), detached jobs (generate/download/export), resync saat
   visible, izin notifikasi. Mengembalikan: generate/download/export
   tidak mati di latar belakang.
2. **PR-2 (Fase 2)**: Media3 native player + abstraksi backend +
   append dari Rust. Mengembalikan: playback lanjut lintas paragraf
   dengan layar mati + kontrol sistem.
3. **PR-3 (Fase 3)**: migrasi v6 spot di DB + penulis native.
   Mengembalikan: spot tahan process death.
4. **PR-4 (Fase 4)**: banner resume, seksi baterai/OEM di Settings,
   polish. Mengembalikan: ketahanan di perangkat OEM agresif.

Setiap PR: `pnpm build` + `cargo test` hijau (lokal untuk frontend,
CI untuk Rust/Android sesuai kebijakan repo), APK signed ter-build
di Actions, dan uji manual di perangkat untuk kriteria §7 yang relevan
dengan fase tersebut.
