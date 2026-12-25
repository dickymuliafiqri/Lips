# Lips

Local audiobook TTS generator: Tauri 2 + Vue 3 (Vite) + SQLite.

Text in (paste or `.txt`) → split into paragraph segments → TTS (Rust native, in-process) → audio per segment → listen / resume.

## Layout

```
Lips/
  app/          Vue 3 SPA (Vite + TypeScript, Tailwind v4, Pinia, Vue Router)
  src-tauri/    Rust core (Tauri 2, SQLite via tauri-plugin-sql + rusqlite, commands)
```

## Requirements

- Node 20+ and pnpm
- Rust stable and the Tauri prerequisites for your OS

## Run (dev)

```bash
cd app
pnpm install
pnpm tauri dev
```

The first `cargo` build takes a while. The Rust crate lives in `../src-tauri` and is built by the Tauri CLI.

## Build frontend only

```bash
cd app
pnpm build        # outputs app/dist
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
