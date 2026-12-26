# Lips

Local audiobook TTS generator: Tauri 2 + Vue 3 (Vite) + SQLite.

Text in (paste or `.txt`) → split into paragraph segments → TTS (Rust native, in-process) → audio per segment → listen / resume.

## Layout

Standard Tauri layout: frontend at the project root, Rust backend in `src-tauri/`.

```
Lips/
  src/            Vue 3 SPA source (Vite + TypeScript, Tailwind v4, Pinia, Vue Router)
  public/
  index.html
  package.json
  vite.config.ts
  src-tauri/      Rust core (Tauri 2, SQLite via tauri-plugin-sql + rusqlite, commands)
```

## Requirements

- Node 20+ and pnpm
- Rust stable and the Tauri prerequisites for your OS

## Run (dev)

```bash
pnpm install
pnpm tauri dev
```

Run from the project root (the folder that contains `src-tauri/`). The first `cargo` build takes a while.

## Build frontend only

```bash
pnpm build        # outputs dist/
```

## Check the Rust side

```bash
cd src-tauri
cargo check
```

## Database

SQLite file `lips.db` in the app config dir. Schema lives in `src-tauri/migrations/schema.sql` and is applied once (guarded, `PRAGMA user_version = 1`) by both the tauri-plugin-sql migrator and the Rust setup code.

## Status

M0/M1 scaffold: library, import (paste/.txt), paragraph splitting, chapters and segment list. TTS engines (Piper/Kokoro) land in M2, player in M4. See `PLAN.md`.
