<p align="center">
  <img src="src-tauri/icons/lips-anime-icon-1024.png" width="112" alt="Ikon Lips">
</p>

# Lips

[English](README.md) | **Bahasa Indonesia**

Lips mengubah teks novel menjadi audiobook yang bisa didengarkan di HP. Kamu tempel teks, pilih file `.txt`, atau impor satu volume PDF, lalu Lips membacanya paragraf demi paragraf dengan suara buatan di perangkatmu sendiri.

<p align="center">
  <img src="assets/3.jpg" width="300" alt="Rak novel di Lips">
  <img src="assets/2.jpg" width="300" alt="Halaman novel dengan cover, sinopsis, dan tombol Import PDF">
  <img src="assets/1.jpg" width="300" alt="Pencarian judul untuk mengisi metadata novel">
</p>

<p align="center">
  Rak novel &nbsp;·&nbsp; Halaman novel &nbsp;·&nbsp; Pencarian metadata judul
</p>

## Cara memakai

1. **Tambah novel.** Ketik judulnya. Pilih satu hasil pencarian agar cover, pengarang, dan sinopsis terisi otomatis, atau isi sendiri kalau tidak ketemu.
2. **Buat volume, lalu tambah chapter.** Isi chapter dengan menempel teks atau memilih file `.txt`. Untuk satu volume utuh, pakai tombol **Import PDF** di halaman novel. PDF akan dipecah menjadi beberapa chapter sesuai daftar isinya.
3. **Pilih suara.** Buka halaman **Engines**, lalu unduh satu mesin suara. Supertonic adalah pilihan yang direkomendasikan untuk bahasa Indonesia dan Inggris. Selama pengunduhan perlu internet; setelah itu Lips bekerja offline.
4. **Generate, lalu dengarkan.** Tekan tombol generate dan tunggu sampai paragraf selesai dibuat. Layar boleh mati: notifikasi di status bar menampilkan progres, dan player melanjutkan ke paragraf berikutnya sendiri.
5. **Ekspor bila perlu.** Satu chapter atau satu buku bisa disimpan menjadi file MP3 atau WAV.

## Fitur utama

- Bahasa Indonesia dan Inggris, dengan beberapa pilihan suara.
- Posisi terakhir didengar disimpan per chapter, jadi kamu bisa lanjut dari paragraf terakhir.
- Kecepatan dengar bisa diatur dari 0,5× sampai 2,5×.
- Impor PDF per volume, dengan pratinjau daftar chapter sebelum teks ditulis.
- Halaman **Logs** mencatat aktivitas aplikasi. Kalau ada kendala, catatan itu bisa diekspor dan dikirim untuk diperiksa.

## Unduh

Rilis terbaru ada di [GitHub Releases](https://github.com/dickymuliafiqri/Lips/releases/latest). Saat ini tersedia APK Android arm64.

Isi novel dan audio tersimpan di perangkatmu. Pencarian metadata mengirim judul yang kamu ketik ke Open Library, AniList, atau WebNovel untuk mengambil cover dan keterangan buku. Setiap model suara punya lisensi sendiri; kreditnya ditampilkan di halaman Engines.

## Untuk pengembang

Lips dibangun dengan Tauri 2, Vue 3, dan SQLite. Model suara berjalan di dalam aplikasi (bukan layanan server), jadi tidak ada Python di sisi pengguna.

```bash
pnpm install
pnpm tauri dev
```

Detail rilis per versi ada di [CHANGELOG.md](CHANGELOG.md), dan rencana pengembangan ada di [PLAN.md](PLAN.md).
