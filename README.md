<p align="center">
  <img src="src-tauri/icons/lips-anime-icon-1024.png" width="112" alt="Lips icon">
</p>

# Lips

**English** | [Bahasa Indonesia](README.id.md)

Lips turns novel text into an audiobook you can listen to on your phone. Paste text, pick a `.txt` file, or import a whole volume as a PDF, and Lips reads it aloud paragraph by paragraph with voices that run on your own device.

<p align="center">
  <img src="assets/3.jpg" width="300" alt="Your novel shelf in Lips">
  <img src="assets/2.jpg" width="300" alt="Novel page with cover, synopsis, and Import PDF button">
  <img src="assets/1.jpg" width="300" alt="Title search that fills novel metadata">
</p>

<p align="center">
  Your shelf &nbsp;·&nbsp; Novel page &nbsp;·&nbsp; Title metadata search
</p>

## How to use

1. **Add a novel.** Type its title. Pick a search result and Lips fills in the cover, author, and synopsis for you, or type them yourself if nothing matches.
2. **Create a volume, then add chapters.** Fill a chapter by pasting text or choosing a `.txt` file. For a whole volume, use **Import PDF** on the novel page. The PDF is split into chapters following its own table of contents.
3. **Pick a voice.** Open **Engines** and download one voice model. Supertonic is the recommended pick for Indonesian and English. You need internet for this one download; after that, Lips works offline.
4. **Generate, then listen.** Press generate and wait for the paragraphs to finish. Your screen can stay off: a notification in the status bar shows progress, and the player moves to the next paragraph by itself.
5. **Export if you want a file.** Save one chapter or a whole book as MP3 or WAV.

## Features

- Indonesian and English voices, with several to choose from.
- Your last position is saved per chapter, so you can resume from the last paragraph.
- Listening speed adjusts from 0.5× to 2.5×.
- PDF import per volume, with a preview of the chapter list before anything is written.
- A **Logs** page records what the app did. If something goes wrong, you can export those notes and send them for a closer look.

## Download

The latest release is on [GitHub Releases](https://github.com/dickymuliafiqri/Lips/releases/latest). An Android arm64 APK is available now.

Your novel text and audio stay on your device. Title searches for metadata send the title you typed to Open Library, AniList, or WebNovel to fetch the cover and book details. Each voice model carries its own license; credits are shown on the Engines page.

## For developers

Lips is built with Tauri 2, Vue 3, and SQLite. Voice models run inside the app rather than on a server, so end users never need Python.

```bash
pnpm install
pnpm tauri dev
```

Release notes per version live in [CHANGELOG.md](CHANGELOG.md), and the development plan is in [PLAN.md](PLAN.md).
