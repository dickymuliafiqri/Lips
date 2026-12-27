<p align="center">
  <img src="src-tauri/icons/lips-anime-icon-1024.png" alt="Lips" width="170">
</p>

<h1 align="center">Lips</h1>

<p align="center">
  <a href="README.md">English</a> · <b>Bahasa Indonesia</b>
</p>

<p align="center">
  <b>Ubah teks novel dan PDF menjadi audiobook di HP kamu. Berjalan offline.</b>
</p>

<p align="center">
  <img alt="status" src="https://img.shields.io/badge/status-0.1.0-F5A623">
  &nbsp;<img alt="source" src="https://img.shields.io/badge/source-public_code-2EA44F">
  &nbsp;<img alt="binary" src="https://img.shields.io/badge/binary-APK_arm64-blue">
  &nbsp;<img alt="privacy" src="https://img.shields.io/badge/privacy-on--device_by_default-2EA44F">
</p>

<p align="center">
  <a href="https://github.com/dickymuliafiqri/Lips/releases/latest">
    <img alt="Unduh di GitHub Releases" src="https://img.shields.io/badge/Unduh_di_GitHub_Releases-F5A623?style=for-the-badge" height="48">
  </a>
</p>

---

Lips memberi suara pada cerita di HP kamu. Tempel satu chapter, pilih file
`.txt`, atau impor satu volume utuh sebagai PDF, lalu Lips membacanya dengan
keras paragraf demi paragraf memakai suara yang berjalan di perangkatmu.
Generate dan pemutaran tetap berjalan walau layar mati, dan notifikasi
menunjukkan sudah sampai mana prosesnya.

## Fitur

- **Teks masuk, audiobook jadi.** Tempel teks, impor `.txt`, atau impor satu volume PDF lalu dapatkan chapter yang sudah terpisah menurut daftar isinya
- **Suara Indonesia dan Inggris.** Beberapa mesin suara untuk diunduh, dengan Supertonic sebagai pilihan yang direkomendasikan untuk kedua bahasa
- **Pemutaran dan generate di latar belakang.** Layar boleh mati; pemutaran lanjut dari paragraf ke paragraf, dan notifikasi generate menampilkan progres, waktu berlalu, dan sisa waktu
- **Lanjut dari posisi terakhir.** Paragraf dan posisi terakhir tersimpan per chapter, dan kecepatan dengar bisa diatur dari 0,5× sampai 2,5×
- **Metadata sekali ketuk.** Cari judul dan Lips mengisi cover, pengarang, dan sinopsis dari Open Library, AniList, atau WebNovel
- **Ekspor audio kamu.** Simpan satu chapter atau satu buku sebagai MP3 atau WAV
- **Privat secara default.** Teks dan audiomu tetap di perangkat; hanya pencarian judul dan pengunduhan model suara yang memakai jaringan
- **Gratis, tanpa akun**

## Tangkapan layar

<p align="center">
  <img src="assets/3.jpg" alt="Rak novel kamu" width="240">
  &nbsp;<img src="assets/2.jpg" alt="Halaman novel dengan cover, sinopsis, dan Import PDF" width="240">
  &nbsp;<img src="assets/1.jpg" alt="Pencarian judul yang mengisi metadata novel" width="240">
</p>

## Pasang

- **[GitHub Releases](https://github.com/dickymuliafiqri/Lips/releases/latest)**: ambil APK arm64 terbaru dan pasang di HP Android kamu.

Setelah terpasang, tambah satu novel, unduh suara dari halaman **Engines**,
lalu generate chapter pertamamu.

## Mesin suara

Lips tidak membawa suara bawaan: wizard penyiapan dan halaman **Engines**
mengunduh model sesuai bahasamu ke penyimpanan aplikasi, dan sejak itu Lips
berbicara secara offline. Supertonic mencakup bahasa Indonesia dan Inggris
dan jadi rekomendasi default; Piper dan mesin katalog lain tersedia kalau
kamu mau. Setiap model punya lisensinya sendiri, dan kreditnya ditampilkan
di halaman Engines.

## Lisensi

Lips dirilis sebagai sumber terbuka publik non-komersial. Model suara dan
datanya membawa lisensi masing-masing, yang kreditnya tampil di halaman
Engines di dalam aplikasi.

## Untuk pengembang

Lips dibangun dengan Tauri 2, Vue 3, dan SQLite. Model suara berjalan di
dalam aplikasi, jadi pengguna akhir tidak perlu Python.

```bash
pnpm install
pnpm tauri dev
```

Catatan rilis per versi ada di [CHANGELOG.md](CHANGELOG.md), dan rencana
pengembangan ada di [PLAN.md](PLAN.md).
