<p align="center">
  <img src="src-tauri/icons/lips-anime-icon-1024.png" alt="Lips" width="170">
</p>

<h1 align="center">Lips</h1>

<p align="center">
  <b>English</b> · <a href="README.id.md">Bahasa Indonesia</a>
</p>

<p align="center">
  <b>Turn novel text and PDFs into audiobooks on your phone. Works offline.</b>
</p>

<p align="center">
  <img alt="status" src="https://img.shields.io/badge/status-0.1.0-F5A623">
  &nbsp;<img alt="source" src="https://img.shields.io/badge/source-public_code-2EA44F">
  &nbsp;<img alt="binary" src="https://img.shields.io/badge/binary-APK_arm64-blue">
  &nbsp;<img alt="privacy" src="https://img.shields.io/badge/privacy-on--device_by_default-2EA44F">
</p>

<p align="center">
  <a href="https://github.com/dickymuliafiqri/Lips/releases/latest">
    <img alt="Get it on GitHub Releases" src="https://img.shields.io/badge/Get_it_on_GitHub_Releases-F5A623?style=for-the-badge" height="48">
  </a>
</p>

---

Lips gives the stories on your phone a voice. Paste a chapter, pick a `.txt`
file, or import a whole volume as a PDF, and Lips reads it aloud paragraph by
paragraph with voices that run on your device. Generation and playback keep
going with the screen off, and a notification shows how far along they are.

## Features

- **Text in, audiobook out.** Paste text, import `.txt`, or import one PDF volume and get chapters split by its table of contents
- **Indonesian and English voices.** Several engines to download, with Supertonic as the recommended pick for both languages
- **Background playback and generation.** The screen can stay off; playback moves from paragraph to paragraph, and the generation notification shows progress, elapsed time, and time remaining
- **Resume where you stopped.** Your last paragraph and position are saved per chapter, and listening speed adjusts from 0.5× to 2.5×
- **Metadata in one tap.** Search a title and Lips fills in the cover, author, and synopsis from Open Library, AniList, or WebNovel
- **Export your audio.** Save one chapter or a whole book as MP3 or WAV
- **Private by default.** Your text and audio stay on your device; only title searches and voice model downloads use the network
- **Free, no accounts**

## Screenshots

<p align="center">
  <img src="assets/3.jpg" alt="Your novel shelf" width="240">
  &nbsp;<img src="assets/2.jpg" alt="Novel page with cover, synopsis, and Import PDF" width="240">
  &nbsp;<img src="assets/1.jpg" alt="Title search that fills in novel metadata" width="240">
</p>

## Install

- **[GitHub Releases](https://github.com/dickymuliafiqri/Lips/releases/latest)**: grab the latest arm64 APK and install it on your Android phone.

After installing, add a novel, download a voice from the **Engines** page,
then generate your first chapter.

## Engines

Lips includes no built-in voice: the setup wizard and the **Engines** page
download a model for your language into app storage, and from then on Lips
speaks offline. Supertonic covers Indonesian and English and is the default
recommendation; Piper and other catalog engines are there if you want them.
Each model keeps its own license, and the credits are shown on the Engines
page.

## License

Lips is released as public, non-commercial open source. Voice models and
their data carry their own licenses, credited on the Engines page in the app.

## For developers

Lips is built with Tauri 2, Vue 3, and SQLite. Voice models run inside the
app, so end users never need Python.

```bash
pnpm install
pnpm tauri dev
```

Release notes per version live in [CHANGELOG.md](CHANGELOG.md), and the
development plan is in [PLAN.md](PLAN.md).
