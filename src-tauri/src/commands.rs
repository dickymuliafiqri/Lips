use rusqlite::Connection;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{Manager, State};
use uuid::Uuid;

use crate::logging::{self, Level};

/// Full schema. Every statement is guarded so this can run on every startup,
/// on top of whatever tauri-plugin-sql's migrator already applied.
pub const SCHEMA: &str = include_str!("../migrations/schema.sql");

/// v2 migration: generation control, per-segment progress, playback position.
pub const SCHEMA_V2: &str = include_str!("../migrations/v2.sql");

/// v3 migration: per-segment effort.
pub const SCHEMA_V3: &str = include_str!("../migrations/v3.sql");

/// v4 migration: volumes above chapters.
pub const SCHEMA_V4: &str = include_str!("../migrations/v4.sql");

/// v5 migration: word timings for karaoke highlighting.
pub const SCHEMA_V5: &str = include_str!("../migrations/v5.sql");

/// v6 migration: per-chapter playback spots.
pub const SCHEMA_V6: &str = include_str!("../migrations/v6.sql");

/// v7 migration: application log ring buffer.
pub const SCHEMA_V7: &str = include_str!("../migrations/v7.sql");

/// v8 migration: book metadata (description, genres, source record).
pub const SCHEMA_V8: &str = include_str!("../migrations/v8.sql");

/// One migration entry, shared by the tauri-plugin-sql migrator and the Rust
/// fallback runner so both paths apply exactly the same SQL exactly once.
pub const MIGRATION_VERSION: i64 = 8;
pub const MIGRATION_DESCRIPTION: &str = "initial schema";

pub struct Db(pub std::sync::Arc<std::sync::Mutex<Connection>>);

/// Cooperative stop flag for the active chapter generation job.
#[derive(Default)]
pub struct GenerationGate(pub std::sync::Arc<std::sync::Mutex<Option<String>>>);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub cover_path: Option<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub metadata_source: Option<String>,
    pub metadata_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub chapter_count: i64,
}

/// Columns selected for every `Book` read, in `book_from_row` order.
const BOOK_COLUMNS: &str = "b.id, b.title, b.author, b.cover_path, b.description, b.genres,
    b.metadata_source, b.metadata_id, b.created_at, b.updated_at";

fn book_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Book> {
    let genres_raw: Option<String> = r.get(5)?;
    Ok(Book {
        id: r.get(0)?,
        title: r.get(1)?,
        author: r.get(2)?,
        cover_path: r.get(3)?,
        description: r.get(4)?,
        genres: genres_raw
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .unwrap_or_default(),
        metadata_source: r.get(6)?,
        metadata_id: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
        chapter_count: r.get(10)?,
    })
}

/// Stores genres as a JSON array (NULL when empty).
fn genres_json(genres: &[String]) -> Option<String> {
    if genres.is_empty() {
        None
    } else {
        serde_json::to_string(genres).ok()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub id: String,
    pub book_id: String,
    pub idx: i64,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub chapter_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub id: String,
    pub book_id: String,
    pub idx: i64,
    pub title: String,
    pub raw_text: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub segment_count: i64,
    pub volume_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: String,
    pub chapter_id: String,
    pub idx: i64,
    pub text: String,
    pub status: String,
    pub audio_path: Option<String>,
    pub duration_ms: Option<i64>,
    pub engine_id: Option<String>,
    pub voice_id: Option<String>,
    pub speed: f64,
    pub effort: String,
    pub error_msg: Option<String>,
    pub updated_at: i64,
}

type CmdResult<T> = Result<T, String>;

fn open_db(path: &PathBuf) -> Result<Connection, String> {
    let conn = Connection::open(path).map_err(|e| format!("open db: {e}"))?;
    init_connection(&conn)?;
    Ok(conn)
}

fn init_connection(conn: &Connection) -> Result<(), String> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
        .map_err(|e| format!("pragma: {e}"))?;
    run_migrations(conn)
}

/// Applies the schema unless the database already records this migration.
pub fn run_migrations(conn: &Connection) -> Result<(), String> {
    let user_version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|e| format!("user_version: {e}"))?;
    if user_version >= MIGRATION_VERSION {
        return Ok(());
    }
    if user_version < 1 {
        conn.execute_batch(SCHEMA).map_err(|e| format!("schema: {e}"))?;
    }
    if user_version < 2 {
        // ALTER TABLE ADD COLUMN is not idempotent; skip if v2 already ran.
        let has_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('segments') WHERE name = 'retry_count'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        let sql = if has_col > 0 {
            // Only the idempotent parts remain.
            "\
CREATE TABLE IF NOT EXISTS playback_state (
  id          INTEGER PRIMARY KEY CHECK (id = 1),
  chapter_id  TEXT,
  segment_id  TEXT,
  position_ms INTEGER NOT NULL DEFAULT 0,
  speed       REAL NOT NULL DEFAULT 1.0,
  updated_at  INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS jobs (
  id         TEXT PRIMARY KEY,
  chapter_id TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  status     TEXT NOT NULL,
  started_at INTEGER NOT NULL,
  finished_at INTEGER,
  progress   INTEGER NOT NULL DEFAULT 0
);"
        } else {
            SCHEMA_V2
        };
        conn.execute_batch(sql).map_err(|e| format!("schema v2: {e}"))?;
    }
    if user_version < 3 {
        let has_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('segments') WHERE name = 'effort'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_col == 0 {
            conn.execute_batch(SCHEMA_V3).map_err(|e| format!("schema v3: {e}"))?;
        }
    }
    if user_version < 4 {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS volumes (
               id         TEXT PRIMARY KEY,
               book_id    TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
               idx        INTEGER NOT NULL,
               title      TEXT NOT NULL DEFAULT 'Volume 1',
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL,
               UNIQUE (book_id, idx)
             );
             CREATE INDEX IF NOT EXISTS idx_volumes_book ON volumes(book_id, idx);",
        )
        .map_err(|e| format!("schema v4 volumes: {e}"))?;
        let has_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('chapters') WHERE name = 'volume_id'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_col == 0 {
            conn.execute_batch(
                "ALTER TABLE chapters ADD COLUMN volume_id TEXT REFERENCES volumes(id) ON DELETE CASCADE;",
            )
            .map_err(|e| format!("schema v4 chapters: {e}"))?;
        }
        conn.execute_batch("CREATE INDEX IF NOT EXISTS idx_chapters_volume ON chapters(volume_id, idx);")
            .map_err(|e| format!("schema v4 index: {e}"))?;
    }
    if user_version < 5 {
        let has_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('segments') WHERE name = 'words_json'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if has_col == 0 {
            conn.execute_batch(
                "ALTER TABLE segments ADD COLUMN words_json TEXT;",
            )
            .map_err(|e| format!("schema v5: {e}"))?;
        }
    }
    if user_version < 6 {
        conn.execute_batch(SCHEMA_V6).map_err(|e| format!("schema v6: {e}"))?;
    }
    if user_version < 7 {
        conn.execute_batch(SCHEMA_V7).map_err(|e| format!("schema v7: {e}"))?;
    }
    if user_version < 8 {
        // ALTER TABLE is not idempotent: skip columns that already exist.
        for (column, decl) in [
            ("description", "TEXT"),
            ("genres", "TEXT"),
            ("metadata_source", "TEXT"),
            ("metadata_id", "TEXT"),
        ] {
            let has_col: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM pragma_table_info('books') WHERE name = '{column}'"),
                    [],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if has_col == 0 {
                conn.execute_batch(&format!("ALTER TABLE books ADD COLUMN {column} {decl};"))
                    .map_err(|e| format!("schema v8 {column}: {e}"))?;
            }
        }
    }
    conn.execute_batch(&format!("PRAGMA user_version = {MIGRATION_VERSION};"))
        .map_err(|e| format!("user_version set: {e}"))?;
    Ok(())
}

pub fn open_database(app: &tauri::App) -> Result<Connection, String> {
    // tauri-plugin-sql resolves `sqlite:lips.db` against `app_config_dir()`,
    // so the Rust side opens the exact same file.
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("app config dir: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("create data dir: {e}"))?;
    open_db(&dir.join("lips.db"))
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Mirrors `splitParagraphs` in `app/src/lib/text.ts`: blank-line paragraphs,
/// long paragraphs split into sentence chunks of at most 600 chars, hard split
/// as a fallback.
pub fn split_paragraphs(raw: &str) -> Vec<String> {
    let max = 600usize;
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in raw.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                paragraphs.push(current.join(" "));
                current.clear();
            }
        } else {
            current.push(line.trim());
        }
    }
    if !current.is_empty() {
        paragraphs.push(current.join(" "));
    }

    let mut out: Vec<String> = Vec::new();
    for p in paragraphs {
        let p = p.trim().to_string();
        if p.is_empty() {
            continue;
        }
        if p.chars().count() <= max {
            out.push(p);
            continue;
        }

        // Sentence boundaries: punctuation followed by whitespace.
        let chars: Vec<char> = p.chars().collect();
        let mut boundaries: Vec<usize> = Vec::new();
        let mut i = 0usize;
        while i < chars.len() {
            if matches!(chars[i], '.' | '!' | '?') {
                let mut j = i + 1;
                while j < chars.len() && matches!(chars[j], '.' | '!' | '?' | '"' | '\'' | ')' | ']') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_whitespace() {
                    while j < chars.len() && chars[j].is_whitespace() {
                        j += 1;
                    }
                    boundaries.push(j);
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
        if boundaries.last().copied() != Some(chars.len()) {
            boundaries.push(chars.len());
        }

        let mut buffer = String::new();
        let mut last = 0usize;
        for boundary in boundaries {
            let piece: String = chars[last..boundary].iter().collect();
            last = boundary;
            if piece.trim().is_empty() {
                continue;
            }
            if piece.chars().count() > max {
                if !buffer.trim().is_empty() {
                    out.push(buffer.trim().to_string());
                    buffer.clear();
                }
                out.extend(hard_split(&piece, max));
                continue;
            }
            if buffer.chars().count() + piece.chars().count() > max && !buffer.trim().is_empty() {
                out.push(buffer.trim().to_string());
                buffer.clear();
            }
            buffer.push_str(&piece);
        }
        if !buffer.trim().is_empty() {
            out.push(buffer.trim().to_string());
        }
    }
    out.into_iter().filter(|s| !s.is_empty()).collect()
}

fn hard_split(text: &str, max: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text.trim().to_string();
    while rest.chars().count() > max {
        let chars: Vec<char> = rest.chars().collect();
        let mut cut = max;
        if let Some(pos) = chars[..max].iter().rposition(|c| *c == ' ') {
            if pos > max / 3 {
                cut = pos;
            }
        }
        let piece: String = chars[..cut].iter().collect();
        let piece = piece.trim().to_string();
        if !piece.is_empty() {
            parts.push(piece);
        }
        rest = chars[cut..].iter().collect::<String>().trim().to_string();
    }
    if !rest.is_empty() {
        parts.push(rest);
    }
    parts
}

#[tauri::command]
pub async fn list_books(db: State<'_, Db>) -> CmdResult<Vec<Book>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {BOOK_COLUMNS},
                    (SELECT COUNT(*) FROM chapters c WHERE c.book_id = b.id)
             FROM books b ORDER BY b.updated_at DESC"
        ))
        .map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], book_from_row).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn create_book(
    db: State<'_, Db>,
    title: String,
    author: Option<String>,
    cover_path: Option<String>,
    description: Option<String>,
    genres: Option<Vec<String>>,
    metadata_source: Option<String>,
    metadata_id: Option<String>,
) -> CmdResult<Book> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = new_id();
    let now = now_ms();
    let genres = genres.unwrap_or_default();
    conn.execute(
        "INSERT INTO books (id, title, author, cover_path, description, genres,
                            metadata_source, metadata_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        rusqlite::params![
            id,
            title,
            author,
            cover_path,
            description,
            genres_json(&genres),
            metadata_source,
            metadata_id,
            now,
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    logging::with_context(
        Level::Info,
        "lips::library",
        "book created",
        serde_json::json!({
            "bookId": id, "title": title,
            "hasCover": cover_path.is_some(), "metadataSource": metadata_source,
        }),
    );
    Ok(Book {
        id,
        title,
        author,
        cover_path,
        description,
        genres,
        metadata_source,
        metadata_id,
        created_at: now,
        updated_at: now,
        chapter_count: 0,
    })
}

#[tauri::command]
pub async fn get_book(db: State<'_, Db>, id: String) -> CmdResult<Option<Book>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {BOOK_COLUMNS},
                    (SELECT COUNT(*) FROM chapters c WHERE c.book_id = b.id)
             FROM books b WHERE b.id = ?1"
        ))
        .map_err(|e| e.to_string())?;
    let mut rows = stmt.query_map([id], book_from_row).map_err(|e| e.to_string())?;
    match rows.next() {
        Some(row) => row.map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn list_volumes(db: State<'_, Db>, book_id: String) -> CmdResult<Vec<Volume>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT v.id, v.book_id, v.idx, v.title, v.created_at, v.updated_at,
                    (SELECT COUNT(*) FROM chapters c WHERE c.volume_id = v.id)
             FROM volumes v WHERE v.book_id = ?1 ORDER BY v.idx ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([book_id], |r| {
            Ok(Volume {
                id: r.get(0)?,
                book_id: r.get(1)?,
                idx: r.get(2)?,
                title: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
                chapter_count: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_volume(db: State<'_, Db>, id: String) -> CmdResult<Option<Volume>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT v.id, v.book_id, v.idx, v.title, v.created_at, v.updated_at,
                    (SELECT COUNT(*) FROM chapters c WHERE c.volume_id = v.id)
             FROM volumes v WHERE v.id = ?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map([id], |r| {
            Ok(Volume {
                id: r.get(0)?,
                book_id: r.get(1)?,
                idx: r.get(2)?,
                title: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
                chapter_count: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    match rows.next() {
        Some(row) => row.map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn create_volume(db: State<'_, Db>, book_id: String, title: String) -> CmdResult<Volume> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = new_id();
    let now = now_ms();
    let title = if title.trim().is_empty() { "Volume 1".to_string() } else { title.trim().to_string() };
    let idx: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(idx) + 1, 0) FROM volumes WHERE book_id = ?1",
            [&book_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO volumes (id, book_id, idx, title, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![id, book_id, idx, title, now, now],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("UPDATE books SET updated_at = ?1 WHERE id = ?2", rusqlite::params![now, book_id])
        .map_err(|e| e.to_string())?;
    Ok(Volume {
        id,
        book_id,
        idx,
        title,
        created_at: now,
        updated_at: now,
        chapter_count: 0,
    })
}

/// Chapters of one volume (or of the whole book when `volume_id` is None).
#[tauri::command]
pub async fn list_volume_chapters(
    db: State<'_, Db>,
    volume_id: Option<String>,
    book_id: Option<String>,
) -> CmdResult<Vec<Chapter>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (sql, param): (&str, String) = match (volume_id, book_id) {
        (Some(v), _) => (
            "SELECT c.id, c.book_id, c.idx, c.title, c.raw_text, c.created_at, c.updated_at,
                    (SELECT COUNT(*) FROM segments s WHERE s.chapter_id = c.id), c.volume_id
             FROM chapters c WHERE c.volume_id = ?1 ORDER BY c.idx ASC",
            v,
        ),
        (None, Some(b)) => (
            "SELECT c.id, c.book_id, c.idx, c.title, c.raw_text, c.created_at, c.updated_at,
                    (SELECT COUNT(*) FROM segments s WHERE s.chapter_id = c.id), c.volume_id
             FROM chapters c WHERE c.book_id = ?1 ORDER BY c.idx ASC",
            b,
        ),
        (None, None) => return Ok(Vec::new()),
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([param], |r| {
            Ok(Chapter {
                id: r.get(0)?,
                book_id: r.get(1)?,
                idx: r.get(2)?,
                title: r.get(3)?,
                raw_text: r.get(4)?,
                created_at: r.get(5)?,
                updated_at: r.get(6)?,
                segment_count: r.get(7)?,
                volume_id: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_chapters(db: State<'_, Db>, book_id: String) -> CmdResult<Vec<Chapter>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.book_id, c.idx, c.title, c.raw_text, c.created_at, c.updated_at,
                    (SELECT COUNT(*) FROM segments s WHERE s.chapter_id = c.id), c.volume_id
             FROM chapters c WHERE c.book_id = ?1 ORDER BY c.idx ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([book_id], |r| {
            Ok(Chapter {
                id: r.get(0)?,
                book_id: r.get(1)?,
                idx: r.get(2)?,
                title: r.get(3)?,
                raw_text: r.get(4)?,
                created_at: r.get(5)?,
                updated_at: r.get(6)?,
                segment_count: r.get(7)?,
                volume_id: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn create_chapter(
    db: State<'_, Db>,
    book_id: String,
    title: String,
    raw_text: String,
    volume_id: Option<String>,
) -> CmdResult<Chapter> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = new_id();
    let now = now_ms();
    let idx: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(idx) + 1, 0) FROM chapters WHERE book_id = ?1",
            [&book_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO chapters (id, book_id, idx, title, raw_text, created_at, updated_at, volume_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![id, book_id, idx, title, raw_text, now, now, volume_id],
    )
    .map_err(|e| e.to_string())?;

    let mut segment_count = 0i64;
    for (i, text) in split_paragraphs(&raw_text).into_iter().enumerate() {
        let sid = new_id();
        conn.execute(
            "INSERT INTO segments (id, chapter_id, idx, text, status, speed, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'pending', 1.0, ?5)",
            rusqlite::params![sid, id, i as i64, text, now],
        )
        .map_err(|e| e.to_string())?;
        segment_count += 1;
    }
    conn.execute(
        "UPDATE books SET updated_at = ?1 WHERE id = ?2",
        rusqlite::params![now, book_id],
    )
    .map_err(|e| e.to_string())?;

    logging::with_context(
        Level::Info,
        "lips::library",
        "chapter created",
        serde_json::json!({
            "chapterId": id, "bookId": book_id, "title": title,
            "segments": segment_count, "textChars": raw_text.chars().count(),
        }),
    );

    Ok(Chapter {
        id,
        book_id,
        idx,
        title,
        raw_text,
        created_at: now,
        updated_at: now,
        segment_count,
        volume_id,
    })
}

#[tauri::command]
pub async fn get_chapter(db: State<'_, Db>, id: String) -> CmdResult<Option<Chapter>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.book_id, c.idx, c.title, c.raw_text, c.created_at, c.updated_at,
                    (SELECT COUNT(*) FROM segments s WHERE s.chapter_id = c.id), c.volume_id
             FROM chapters c WHERE c.id = ?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map([id], |r| {
            Ok(Chapter {
                id: r.get(0)?,
                book_id: r.get(1)?,
                idx: r.get(2)?,
                title: r.get(3)?,
                raw_text: r.get(4)?,
                created_at: r.get(5)?,
                updated_at: r.get(6)?,
                segment_count: r.get(7)?,
                volume_id: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    match rows.next() {
        Some(row) => row.map(Some).map_err(|e| e.to_string()),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn list_segments(db: State<'_, Db>, chapter_id: String) -> CmdResult<Vec<Segment>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, chapter_id, idx, text, status, audio_path, duration_ms, engine_id,
                    voice_id, speed, error_msg, updated_at, effort
             FROM segments WHERE chapter_id = ?1 ORDER BY idx ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([chapter_id], |r| {
            Ok(Segment {
                id: r.get(0)?,
                chapter_id: r.get(1)?,
                idx: r.get(2)?,
                text: r.get(3)?,
                status: r.get(4)?,
                audio_path: r.get(5)?,
                duration_ms: r.get(6)?,
                engine_id: r.get(7)?,
                voice_id: r.get(8)?,
                speed: r.get(9)?,
                error_msg: r.get(10)?,
                updated_at: r.get(11)?,
                effort: r.get(12)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// CRUD: update / delete for books, volumes, chapters and segments.
// Deleting a volume keeps its chapters (they become unfiled); deleting a
// book, chapter or segment also removes the generated audio files on disk.
// ---------------------------------------------------------------------------

fn query_book(conn: &Connection, id: &str) -> CmdResult<Book> {
    conn.query_row(
        &format!(
            "SELECT {BOOK_COLUMNS},
                    (SELECT COUNT(*) FROM chapters c WHERE c.book_id = b.id)
             FROM books b WHERE b.id = ?1"
        ),
        [id],
        book_from_row,
    )
    .map_err(|e| format!("book {id}: {e}"))
}

fn query_volume(conn: &Connection, id: &str) -> CmdResult<Volume> {
    conn.query_row(
        "SELECT v.id, v.book_id, v.idx, v.title, v.created_at, v.updated_at,
                (SELECT COUNT(*) FROM chapters c WHERE c.volume_id = v.id)
         FROM volumes v WHERE v.id = ?1",
        [id],
        |r| {
            Ok(Volume {
                id: r.get(0)?,
                book_id: r.get(1)?,
                idx: r.get(2)?,
                title: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
                chapter_count: r.get(6)?,
            })
        },
    )
    .map_err(|e| format!("volume {id}: {e}"))
}

fn query_chapter(conn: &Connection, id: &str) -> CmdResult<Chapter> {
    conn.query_row(
        "SELECT c.id, c.book_id, c.idx, c.title, c.raw_text, c.created_at, c.updated_at,
                (SELECT COUNT(*) FROM segments s WHERE s.chapter_id = c.id), c.volume_id
         FROM chapters c WHERE c.id = ?1",
        [id],
        |r| {
            Ok(Chapter {
                id: r.get(0)?,
                book_id: r.get(1)?,
                idx: r.get(2)?,
                title: r.get(3)?,
                raw_text: r.get(4)?,
                created_at: r.get(5)?,
                updated_at: r.get(6)?,
                segment_count: r.get(7)?,
                volume_id: r.get(8)?,
            })
        },
    )
    .map_err(|e| format!("chapter {id}: {e}"))
}

fn query_segment(conn: &Connection, id: &str) -> CmdResult<Segment> {
    conn.query_row(
        "SELECT id, chapter_id, idx, text, status, audio_path, duration_ms, engine_id,
                voice_id, speed, error_msg, updated_at, effort
         FROM segments WHERE id = ?1",
        [id],
        |r| {
            Ok(Segment {
                id: r.get(0)?,
                chapter_id: r.get(1)?,
                idx: r.get(2)?,
                text: r.get(3)?,
                status: r.get(4)?,
                audio_path: r.get(5)?,
                duration_ms: r.get(6)?,
                engine_id: r.get(7)?,
                voice_id: r.get(8)?,
                speed: r.get(9)?,
                error_msg: r.get(10)?,
                updated_at: r.get(11)?,
                effort: r.get(12)?,
            })
        },
    )
    .map_err(|e| format!("segment {id}: {e}"))
}

fn app_data_dir(app: &tauri::AppHandle) -> CmdResult<PathBuf> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("app data dir: {e}"))
}

fn remove_chapter_audio(data_dir: &PathBuf, chapter_id: &str) {
    let dir = crate::engine::store::audio_root(data_dir).join(chapter_id);
    let _ = std::fs::remove_dir_all(dir);
}

fn remove_segment_audio(data_dir: &PathBuf, rel: &Option<String>) {
    if let Some(rel) = rel {
        let _ = std::fs::remove_file(data_dir.join(rel));
    }
}

/// Optional fields of an update: `Some` replaces the column (including
/// `Some(None)` to clear it), `None` leaves it untouched.
#[derive(Default, Clone)]
pub struct BookMetadataUpdate {
    pub cover_path: Option<Option<String>>,
    pub description: Option<Option<String>>,
    pub genres: Option<Vec<String>>,
    pub metadata_source: Option<Option<String>>,
    pub metadata_id: Option<Option<String>>,
}

fn update_book_conn(
    conn: &Connection,
    id: &str,
    title: &str,
    author: Option<&str>,
    meta: &BookMetadataUpdate,
) -> CmdResult<Book> {
    let title = title.trim();
    if title.is_empty() {
        return Err("book title must not be empty".into());
    }
    let now = now_ms();
    conn.execute(
        "UPDATE books SET title = ?1, author = ?2, updated_at = ?3 WHERE id = ?4",
        rusqlite::params![title, author, now, id],
    )
    .map_err(|e| e.to_string())?;
    if let Some(cover) = &meta.cover_path {
        conn.execute("UPDATE books SET cover_path = ?1 WHERE id = ?2", rusqlite::params![cover, id])
            .map_err(|e| e.to_string())?;
    }
    if let Some(description) = &meta.description {
        conn.execute("UPDATE books SET description = ?1 WHERE id = ?2", rusqlite::params![description, id])
            .map_err(|e| e.to_string())?;
    }
    if let Some(genres) = &meta.genres {
        conn.execute(
            "UPDATE books SET genres = ?1 WHERE id = ?2",
            rusqlite::params![genres_json(genres), id],
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(source) = &meta.metadata_source {
        conn.execute("UPDATE books SET metadata_source = ?1 WHERE id = ?2", rusqlite::params![source, id])
            .map_err(|e| e.to_string())?;
    }
    if let Some(metadata_id) = &meta.metadata_id {
        conn.execute("UPDATE books SET metadata_id = ?1 WHERE id = ?2", rusqlite::params![metadata_id, id])
            .map_err(|e| e.to_string())?;
    }
    query_book(conn, id)
}

fn delete_volume_conn(conn: &Connection, id: &str) -> CmdResult<()> {
    // Chapters survive the volume: they become unfiled instead of cascading away.
    conn.execute(
        "UPDATE chapters SET volume_id = NULL WHERE volume_id = ?1",
        [id],
    )
    .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM volumes WHERE id = ?1", [id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Updates a chapter's text (re-splits into fresh pending paragraphs when the
/// text changed) and/or its title and volume. Returns `(chapter, text_changed)`.
fn update_chapter_conn(
    conn: &Connection,
    id: &str,
    title: &str,
    raw_text: Option<&str>,
    volume_id: Option<&str>,
) -> CmdResult<(Chapter, bool)> {
    let title = title.trim();
    if title.is_empty() {
        return Err("chapter title must not be empty".into());
    }
    let (old_text, book_id): (String, String) = conn
        .query_row("SELECT raw_text, book_id FROM chapters WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .map_err(|e| format!("chapter {id}: {e}"))?;
    let now = now_ms();
    let text_changed = matches!(raw_text, Some(t) if t != old_text.as_str());
    if text_changed {
        let new_text = raw_text.expect("checked above");
        conn.execute("DELETE FROM segments WHERE chapter_id = ?1", [id])
            .map_err(|e| e.to_string())?;
        for (i, text) in split_paragraphs(new_text).into_iter().enumerate() {
            conn.execute(
                "INSERT INTO segments (id, chapter_id, idx, text, status, speed, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'pending', 1.0, ?5)",
                rusqlite::params![new_id(), id, i as i64, text, now],
            )
            .map_err(|e| e.to_string())?;
        }
        conn.execute(
            "UPDATE chapters SET title = ?1, raw_text = ?2, volume_id = ?3, updated_at = ?4 WHERE id = ?5",
            rusqlite::params![title, new_text, volume_id, now, id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE chapters SET title = ?1, volume_id = ?2, updated_at = ?3 WHERE id = ?4",
            rusqlite::params![title, volume_id, now, id],
        )
        .map_err(|e| e.to_string())?;
    }
    conn.execute("UPDATE books SET updated_at = ?1 WHERE id = ?2", rusqlite::params![now, book_id])
        .map_err(|e| e.to_string())?;
    Ok((query_chapter(conn, id)?, text_changed))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn update_book(
    db: State<'_, Db>,
    id: String,
    title: String,
    author: Option<String>,
    cover_path: Option<Option<String>>,
    description: Option<Option<String>>,
    genres: Option<Vec<String>>,
    metadata_source: Option<Option<String>>,
    metadata_id: Option<Option<String>>,
) -> CmdResult<Book> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let meta = BookMetadataUpdate {
        cover_path,
        description,
        genres,
        metadata_source,
        metadata_id,
    };
    update_book_conn(&conn, &id, &title, author.as_deref(), &meta)
}

#[tauri::command]
pub async fn delete_book(app: tauri::AppHandle, db: State<'_, Db>, id: String) -> CmdResult<()> {
    let data_dir = app_data_dir(&app)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let chapter_ids: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT id FROM chapters WHERE book_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([&id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    conn.execute("DELETE FROM books WHERE id = ?1", [&id])
        .map_err(|e| e.to_string())?;
    drop(conn);
    let chapter_count = chapter_ids.len();
    for chapter_id in chapter_ids {
        remove_chapter_audio(&data_dir, &chapter_id);
    }
    logging::with_context(
        Level::Info,
        "lips::library",
        "book deleted",
        serde_json::json!({ "bookId": id, "chapters": chapter_count }),
    );
    Ok(())
}

#[tauri::command]
pub async fn update_volume(db: State<'_, Db>, id: String, title: String) -> CmdResult<Volume> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let title = title.trim();
    if title.is_empty() {
        return Err("volume title must not be empty".into());
    }
    let now = now_ms();
    conn.execute(
        "UPDATE volumes SET title = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![title, now, id],
    )
    .map_err(|e| e.to_string())?;
    query_volume(&conn, &id)
}

#[tauri::command]
pub async fn delete_volume(db: State<'_, Db>, id: String) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    delete_volume_conn(&conn, &id)
}

#[tauri::command]
pub async fn update_chapter(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    id: String,
    title: String,
    raw_text: Option<String>,
    volume_id: Option<String>,
) -> CmdResult<Chapter> {
    let data_dir = app_data_dir(&app)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let (chapter, text_changed) =
        update_chapter_conn(&conn, &id, &title, raw_text.as_deref(), volume_id.as_deref())?;
    drop(conn);
    if text_changed {
        remove_chapter_audio(&data_dir, &id);
    }
    Ok(chapter)
}

#[tauri::command]
pub async fn delete_chapter(app: tauri::AppHandle, db: State<'_, Db>, id: String) -> CmdResult<()> {
    let data_dir = app_data_dir(&app)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM chapters WHERE id = ?1", [&id])
        .map_err(|e| e.to_string())?;
    drop(conn);
    remove_chapter_audio(&data_dir, &id);
    Ok(())
}

#[tauri::command]
pub async fn create_segment(db: State<'_, Db>, chapter_id: String, text: String) -> CmdResult<Segment> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("paragraph text must not be empty".into());
    }
    let idx: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(idx) + 1, 0) FROM segments WHERE chapter_id = ?1",
            [&chapter_id],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO segments (id, chapter_id, idx, text, status, speed, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'pending', 1.0, ?5)",
        rusqlite::params![id, chapter_id, idx, text, now],
    )
    .map_err(|e| e.to_string())?;
    query_segment(&conn, &id)
}

#[tauri::command]
pub async fn update_segment(
    app: tauri::AppHandle,
    db: State<'_, Db>,
    id: String,
    text: String,
) -> CmdResult<Segment> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("paragraph text must not be empty".into());
    }
    let data_dir = app_data_dir(&app)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let old: Segment = query_segment(&conn, &id)?;
    conn.execute(
        "UPDATE segments SET text = ?1, status = 'pending', audio_path = NULL,
                duration_ms = NULL, engine_id = NULL, voice_id = NULL,
                error_msg = NULL, words_json = NULL, updated_at = ?2
         WHERE id = ?3",
        rusqlite::params![text, now_ms(), id],
    )
    .map_err(|e| e.to_string())?;
    let updated = query_segment(&conn, &id)?;
    drop(conn);
    remove_segment_audio(&data_dir, &old.audio_path);
    Ok(updated)
}

#[tauri::command]
pub async fn delete_segment(app: tauri::AppHandle, db: State<'_, Db>, id: String) -> CmdResult<()> {
    let data_dir = app_data_dir(&app)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let old: Segment = query_segment(&conn, &id)?;
    conn.execute("DELETE FROM segments WHERE id = ?1", [&id])
        .map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE segments SET idx = idx - 1 WHERE chapter_id = ?1 AND idx > ?2",
        rusqlite::params![old.chapter_id, old.idx],
    )
    .map_err(|e| e.to_string())?;
    drop(conn);
    remove_segment_audio(&data_dir, &old.audio_path);
    Ok(())
}

// ---------------------------------------------------------------------------
// Per-chapter playback spots (source of truth for resume; the native player
// service writes the same table while playing in the background).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterSpot {
    pub chapter_id: String,
    pub segment_id: Option<String>,
    pub idx: i64,
    pub position_ms: i64,
    pub speed: f64,
    pub updated_at: i64,
}

fn upsert_spot_conn(conn: &Connection, spot: &ChapterSpot) -> CmdResult<()> {
    conn.execute(
        "INSERT INTO chapter_spots (chapter_id, segment_id, idx, position_ms, speed, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(chapter_id) DO UPDATE SET segment_id = excluded.segment_id,
             idx = excluded.idx, position_ms = excluded.position_ms,
             speed = excluded.speed, updated_at = excluded.updated_at",
        rusqlite::params![
            spot.chapter_id,
            spot.segment_id,
            spot.idx,
            spot.position_ms,
            spot.speed,
            spot.updated_at
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_chapter_spots(db: State<'_, Db>) -> CmdResult<Vec<ChapterSpot>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT chapter_id, segment_id, idx, position_ms, speed, updated_at
             FROM chapter_spots ORDER BY updated_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ChapterSpot {
                chapter_id: r.get(0)?,
                segment_id: r.get(1)?,
                idx: r.get(2)?,
                position_ms: r.get(3)?,
                speed: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn save_chapter_spot(db: State<'_, Db>, spot: ChapterSpot) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    upsert_spot_conn(&conn, &spot)
}

#[tauri::command]
pub async fn clear_chapter_spot(db: State<'_, Db>, chapter_id: String) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM chapter_spots WHERE chapter_id = ?1", [&chapter_id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// One book in the "Continue listening" list: its most recent chapter spot.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentListening {
    pub book_id: String,
    pub book_title: String,
    pub book_author: Option<String>,
    pub cover_path: Option<String>,
    pub chapter_id: String,
    pub chapter_title: String,
    pub chapter_idx: i64,
    pub volume_id: Option<String>,
    pub volume_title: Option<String>,
    pub volume_idx: Option<i64>,
    pub segment_id: Option<String>,
    pub segment_idx: i64,
    pub position_ms: i64,
    pub speed: f64,
    pub updated_at: i64,
}

/// Books most recently listened to, one entry per book (newest first), so
/// the Library can offer a "continue listening" rail that jumps straight to
/// the last chapter and position.
#[tauri::command]
pub async fn list_recent_listening(
    db: State<'_, Db>,
    limit: Option<i64>,
) -> CmdResult<Vec<RecentListening>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let limit = limit.unwrap_or(10).clamp(1, 50);
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.title, b.author, b.cover_path,
                    c.id, c.title, c.idx,
                    v.id, v.title, v.idx,
                    s.segment_id, s.idx, s.position_ms, s.speed, s.updated_at
             FROM chapter_spots s
             JOIN chapters c ON c.id = s.chapter_id
             JOIN books b ON b.id = c.book_id
             LEFT JOIN volumes v ON v.id = c.volume_id
             ORDER BY s.updated_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(RecentListening {
                book_id: r.get(0)?,
                book_title: r.get(1)?,
                book_author: r.get(2)?,
                cover_path: r.get(3)?,
                chapter_id: r.get(4)?,
                chapter_title: r.get(5)?,
                chapter_idx: r.get(6)?,
                volume_id: r.get(7)?,
                volume_title: r.get(8)?,
                volume_idx: r.get(9)?,
                segment_id: r.get(10)?,
                segment_idx: r.get(11)?,
                position_ms: r.get(12)?,
                speed: r.get(13)?,
                updated_at: r.get(14)?,
            })
        })
        .map_err(|e| e.to_string())?;
    // Rows are newest first: keep the first occurrence of every book.
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for row in rows {
        let row = row.map_err(|e| e.to_string())?;
        if seen.insert(row.book_id.clone()) {
            out.push(row);
            if out.len() as i64 >= limit {
                break;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod crud_tests {
    use super::*;

    fn test_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for sql in [SCHEMA, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7, SCHEMA_V8] {
            conn.execute_batch(sql).unwrap();
        }
        conn
    }

    fn seed(conn: &Connection) {
        let now = now_ms();
        conn.execute_batch(&format!(
            "INSERT INTO books (id, title, author, cover_path, created_at, updated_at)
               VALUES ('b1', 'Novel', 'Penulis', NULL, {now}, {now});
             INSERT INTO volumes VALUES ('v1', 'b1', 0, 'Volume 1', {now}, {now});
             INSERT INTO chapters (id, book_id, idx, title, raw_text, created_at, updated_at, volume_id)
               VALUES ('c1', 'b1', 0, 'Bab 1', 'Satu.\n\nDua.', {now}, {now}, 'v1');
             INSERT INTO segments (id, chapter_id, idx, text, status, speed, updated_at) VALUES
               ('s1', 'c1', 0, 'Satu.', 'done', 1.0, {now}),
               ('s2', 'c1', 1, 'Dua.', 'done', 1.0, {now});"
        ))
        .unwrap();
    }

    #[test]
    fn update_book_changes_title_and_author() {
        let conn = test_db();
        seed(&conn);
        let book =
            update_book_conn(&conn, "b1", "Judul Baru", Some("Penulis Lain"), &BookMetadataUpdate::default())
                .unwrap();
        assert_eq!(book.title, "Judul Baru");
        assert_eq!(book.author.as_deref(), Some("Penulis Lain"));
        assert_eq!(book.chapter_count, 1);
    }

    #[test]
    fn update_book_sets_and_clears_metadata() {
        let conn = test_db();
        seed(&conn);
        let meta = BookMetadataUpdate {
            cover_path: Some(Some("covers/abc.jpg".into())),
            description: Some(Some("Sinopsis".into())),
            genres: Some(vec!["Fantasy".into(), "Adventure".into()]),
            metadata_source: Some(Some("anilist".into())),
            metadata_id: Some(Some("137514".into())),
        };
        let book = update_book_conn(&conn, "b1", "Novel", Some("Penulis"), &meta).unwrap();
        assert_eq!(book.cover_path.as_deref(), Some("covers/abc.jpg"));
        assert_eq!(book.description.as_deref(), Some("Sinopsis"));
        assert_eq!(book.genres, vec!["Fantasy", "Adventure"]);
        assert_eq!(book.metadata_source.as_deref(), Some("anilist"));
        assert_eq!(book.metadata_id.as_deref(), Some("137514"));

        // None leaves the value untouched, Some(None) clears it.
        let meta = BookMetadataUpdate {
            cover_path: Some(None),
            ..Default::default()
        };
        let book = update_book_conn(&conn, "b1", "Novel", Some("Penulis"), &meta).unwrap();
        assert_eq!(book.cover_path, None);
        assert_eq!(book.description.as_deref(), Some("Sinopsis"), "untouched");
        assert_eq!(book.genres, vec!["Fantasy", "Adventure"], "untouched");

        // The row is persisted, not just returned.
        let listed = query_book(&conn, "b1").unwrap();
        assert_eq!(listed.metadata_source.as_deref(), Some("anilist"));
    }

    #[test]
    fn delete_volume_keeps_chapters_unfiled() {
        let conn = test_db();
        seed(&conn);
        delete_volume_conn(&conn, "v1").unwrap();
        let chapter = query_chapter(&conn, "c1").unwrap();
        assert_eq!(chapter.volume_id, None);
        assert_eq!(chapter.segment_count, 2);
    }

    #[test]
    fn update_chapter_text_resplits_segments() {
        let conn = test_db();
        seed(&conn);
        let (chapter, changed) =
            update_chapter_conn(&conn, "c1", "Bab Satu", Some("Baru satu.\n\nBaru dua.\n\nBaru tiga."), Some("v1"))
                .unwrap();
        assert!(changed);
        assert_eq!(chapter.segment_count, 3);
        let texts: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT text FROM segments WHERE chapter_id = 'c1' ORDER BY idx")
                .unwrap();
            let rows = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap();
            rows.collect::<Result<_, _>>().unwrap()
        };
        assert_eq!(texts, vec!["Baru satu.", "Baru dua.", "Baru tiga."]);
    }

    #[test]
    fn update_chapter_title_only_keeps_segments() {
        let conn = test_db();
        seed(&conn);
        let (chapter, changed) =
            update_chapter_conn(&conn, "c1", "Bab Satu", None, Some("v1")).unwrap();
        assert!(!changed);
        assert_eq!(chapter.title, "Bab Satu");
        assert_eq!(chapter.segment_count, 2);
    }

    #[test]
    fn delete_segment_renumbers_following() {
        let conn = test_db();
        seed(&conn);
        conn.execute("DELETE FROM segments WHERE id = 's1'", []).unwrap();
        conn.execute("UPDATE segments SET idx = idx - 1 WHERE chapter_id = 'c1' AND idx > 0", [])
            .unwrap();
        let seg = query_segment(&conn, "s2").unwrap();
        assert_eq!(seg.idx, 0);
    }

    #[test]
    fn chapter_spots_upsert_and_clear() {
        let conn = test_db();
        seed(&conn);
        let spot = ChapterSpot {
            chapter_id: "c1".into(),
            segment_id: Some("s2".into()),
            idx: 1,
            position_ms: 4200,
            speed: 1.25,
            updated_at: 1000,
        };
        upsert_spot_conn(&conn, &spot).unwrap();
        let mut updated = spot.clone();
        updated.position_ms = 9000;
        updated.updated_at = 2000;
        upsert_spot_conn(&conn, &updated).unwrap();
        let row: (i64, i64) = conn
            .query_row(
                "SELECT position_ms, idx FROM chapter_spots WHERE chapter_id = 'c1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(row, (9000, 1));
        conn.execute("DELETE FROM chapter_spots WHERE chapter_id = 'c1'", [])
            .unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM chapter_spots", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }
}
