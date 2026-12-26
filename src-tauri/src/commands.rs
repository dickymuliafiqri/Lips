use rusqlite::Connection;
use serde::Serialize;
use std::{path::PathBuf, sync::Mutex};
use tauri::{Manager, State};
use uuid::Uuid;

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

/// One migration entry, shared by the tauri-plugin-sql migrator and the Rust
/// fallback runner so both paths apply exactly the same SQL exactly once.
pub const MIGRATION_VERSION: i64 = 5;
pub const MIGRATION_DESCRIPTION: &str = "initial schema";

pub struct Db(pub Mutex<Connection>);

/// Cooperative stop flag for the active chapter generation job.
#[derive(Default)]
pub struct GenerationGate(pub std::sync::Mutex<Option<String>>);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub cover_path: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub chapter_count: i64,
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
    /// Optional word timings for karaoke highlighting (raw JSON from the DB).
    pub words_json: Option<String>,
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
        .prepare(
            "SELECT b.id, b.title, b.author, b.cover_path, b.created_at, b.updated_at,
                    (SELECT COUNT(*) FROM chapters c WHERE c.book_id = b.id)
             FROM books b ORDER BY b.updated_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Book {
                id: r.get(0)?,
                title: r.get(1)?,
                author: r.get(2)?,
                cover_path: r.get(3)?,
                created_at: r.get(4)?,
                updated_at: r.get(5)?,
                chapter_count: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn create_book(
    db: State<'_, Db>,
    title: String,
    author: Option<String>,
) -> CmdResult<Book> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO books (id, title, author, cover_path, created_at, updated_at)
         VALUES (?1, ?2, ?3, NULL, ?4, ?5)",
        rusqlite::params![id, title, author, now, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(Book {
        id,
        title,
        author,
        cover_path: None,
        created_at: now,
        updated_at: now,
        chapter_count: 0,
    })
}

#[tauri::command]
pub async fn get_book(db: State<'_, Db>, id: String) -> CmdResult<Option<Book>> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT b.id, b.title, b.author, b.cover_path, b.created_at, b.updated_at,
                    (SELECT COUNT(*) FROM chapters c WHERE c.book_id = b.id)
             FROM books b WHERE b.id = ?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map([id], |r| {
            Ok(Book {
                id: r.get(0)?,
                title: r.get(1)?,
                author: r.get(2)?,
                cover_path: r.get(3)?,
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
                    voice_id, speed, error_msg, updated_at, effort, words_json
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
                words_json: r.get(13)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
