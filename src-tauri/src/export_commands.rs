//! Chapter export: joins the generated segment WAVs into one audiobook file
//! (MP3 with ID3 tags, or a single WAV), optionally per book with chapter
//! markers in the MP3 comment tag.

use std::path::{Path, PathBuf};

use mp3lame_encoder::{Builder, FlushNoGap, Id3Tag, MonoPcm, Quality};
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::commands::Db;
use crate::logging::{self, Level};

type CmdResult<T> = Result<T, String>;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: String,
    pub bytes: u64,
    pub duration_ms: u64,
    pub segments: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Mp3,
    Wav,
}

impl ExportFormat {
    fn parse(value: &str) -> CmdResult<Self> {
        match value {
            "mp3" => Ok(Self::Mp3),
            "wav" => Ok(Self::Wav),
            other => Err(format!("unsupported export format: {other}")),
        }
    }

    fn ext(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Wav => "wav",
        }
    }
}

struct Clip {
    samples: Vec<f32>,
    sample_rate: u32,
}

/// Reads a mono 16-bit PCM WAV into f32 samples.
fn read_wav(path: &Path) -> CmdResult<Clip> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Int, 16) => reader
            .samples::<i16>()
            .map(|s| s.map(|v| v as f32 / i16::MAX as f32))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("decode {}: {e}", path.display()))?,
        (hound::SampleFormat::Int, 32) => reader
            .samples::<i32>()
            .map(|s| s.map(|v| v as f32 / i32::MAX as f32))
            .collect::<Result<_, _>>()
            .map_err(|e| format!("decode {}: {e}", path.display()))?,
        (hound::SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(|e| format!("decode {}: {e}", path.display()))?,
        (format, bits) => {
            return Err(format!(
                "unsupported WAV {}: {format:?} {bits} bits",
                path.display()
            ))
        }
    };
    let samples = if spec.channels > 1 {
        // Downmix to mono.
        samples
            .chunks(spec.channels as usize)
            .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
            .collect()
    } else {
        samples
    };
    Ok(Clip {
        samples,
        sample_rate: spec.sample_rate,
    })
}

/// Resamples by linear interpolation (only used when segments disagree,
/// which normally never happens).
fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    let ratio = to as f64 / from as f64;
    let out_len = (samples.len() as f64 * ratio) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 / ratio;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        let a = samples.get(idx).copied().unwrap_or(0.0);
        let b = segments_get(samples, idx + 1);
        out.push(a + (b - a) * frac);
    }
    out
}

fn segments_get(samples: &[f32], idx: usize) -> f32 {
    samples.get(idx).copied().unwrap_or(0.0)
}

fn encode_mp3(samples: &[f32], sample_rate: u32, title: &str, artist: &str, comment: &str) -> CmdResult<Vec<u8>> {
    let mut builder = Builder::new().ok_or_else(|| "mp3 encoder init failed".to_string())?;
    builder
        .set_sample_rate(sample_rate)
        .map_err(|e| format!("mp3 sample rate: {e}"))?;
    builder
        .set_num_channels(1)
        .map_err(|e| format!("mp3 channels: {e}"))?;
    builder
        .set_quality(Quality::Best)
        .map_err(|e| format!("mp3 quality: {e}"))?;
    builder
        .set_id3_tag(Id3Tag {
            title: title.as_bytes(),
            artist: artist.as_bytes(),
            album: title.as_bytes(),
            comment: comment.as_bytes(),
            year: b"",
            album_art: &[],
        })
        .map_err(|e| format!("mp3 id3: {e:?}"))?;
    let mut encoder = builder.build().map_err(|e| format!("mp3 build: {e}"))?;

    let mut out = Vec::new();
    let pcm: Vec<i16> = samples
        .iter()
        .map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
        .collect();
    // Encode in blocks; the output slice must be large enough for the worst
    // case (mp3lame wants 1.25 * samples + 7200 bytes).
    const BLOCK: usize = 8192;
    let mut buf = vec![std::mem::MaybeUninit::<u8>::uninit(); mp3lame_encoder::max_required_buffer_size(BLOCK)];
    for block in pcm.chunks(BLOCK) {
        let written = encoder
            .encode(MonoPcm(block), &mut buf)
            .map_err(|e| format!("mp3 encode: {e}"))?;
        out.extend_from_slice(unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, written) });
    }
    let flush_buf = vec![std::mem::MaybeUninit::<u8>::uninit(); mp3lame_encoder::max_required_buffer_size(BLOCK)];
    let mut flush_buf = flush_buf;
    let written = encoder
        .flush::<FlushNoGap>(&mut flush_buf)
        .map_err(|e| format!("mp3 flush: {e}"))?;
    out.extend_from_slice(unsafe { std::slice::from_raw_parts(flush_buf.as_ptr() as *const u8, written) });
    Ok(out)
}

fn encode_wav(samples: &[f32], sample_rate: u32, path: &Path) -> CmdResult<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|e| format!("wav create {}: {e}", path.display()))?;
    for &s in samples {
        writer
            .write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
            .map_err(|e| format!("wav write: {e}"))?;
    }
    writer.finalize().map_err(|e| format!("wav finalize: {e}"))
}

fn sanitize_filename(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
            '_'
        } else {
            c
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "Untitled".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

pub fn exports_root(data_dir: &Path) -> PathBuf {
    data_dir.join("exports")
}

fn app_data(app: &tauri::AppHandle) -> CmdResult<PathBuf> {
    use tauri::Manager;
    app.path()
        .app_data_dir()
        .map_err(|e| format!("app data dir: {e}"))
}

/// Joins the done segments of a chapter (in idx order) into one audio file.
/// `gap_ms` is the silence inserted between paragraphs.
pub fn export_chapter(
    data_dir: &Path,
    conn: &Connection,
    chapter_id: &str,
    format: ExportFormat,
    gap_ms: u32,
) -> CmdResult<ExportResult> {
    let (chapter_title, book_title, book_author): (String, String, Option<String>) = conn
        .query_row(
            "SELECT c.title, b.title, b.author FROM chapters c JOIN books b ON b.id = c.book_id
             WHERE c.id = ?1",
            [chapter_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|e| format!("chapter {chapter_id}: {e}"))?;

    let rows: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT idx, audio_path FROM segments
                 WHERE chapter_id = ?1 AND status = 'done' AND audio_path IS NOT NULL
                 ORDER BY idx ASC",
            )
            .map_err(|e| e.to_string())?;
        let mapped = stmt
            .query_map([chapter_id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        mapped.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    if rows.is_empty() {
        return Err("nothing to export: no paragraph has audio yet".into());
    }

    // Read and join clips, inserting a gap between paragraphs.
    let mut samples: Vec<f32> = Vec::new();
    let mut sample_rate = 0u32;
    let mut paragraph_starts: Vec<(usize, String)> = Vec::new();
    for (idx, rel) in &rows {
        let path = data_dir.join(rel);
        if !path.exists() {
            return Err(format!("audio file missing: {}", path.display()));
        }
        let clip = read_wav(&path)?;
        if sample_rate == 0 {
            sample_rate = clip.sample_rate;
        }
        let clip_samples = if clip.sample_rate != sample_rate {
            resample(&clip.samples, clip.sample_rate, sample_rate)
        } else {
            clip.samples
        };
        if !samples.is_empty() && gap_ms > 0 {
            let gap = (sample_rate as u64 * gap_ms as u64 / 1000) as usize;
            samples.extend(std::iter::repeat_n(0.0, gap));
        }
        paragraph_starts.push((samples.len(), format!("{}", idx + 1)));
        samples.extend(clip_samples);
    }

    let duration_ms = (samples.len() as u64 * 1000) / sample_rate.max(1) as u64;
    let book_dir = exports_root(data_dir).join(sanitize_filename(&book_title));
    std::fs::create_dir_all(&book_dir).map_err(|e| format!("create export dir: {e}"))?;
    let out_path = book_dir.join(format!("{}.{}", sanitize_filename(&chapter_title), format.ext()));

    // Chapter markers for the comment tag, HH:MM:SS offset + title.
    let markers = if format == ExportFormat::Mp3 {
        let lines: Vec<String> = paragraph_starts
            .iter()
            .map(|(pos, label)| {
                let ms = (*pos as u64 * 1000) / sample_rate.max(1) as u64;
                format!("{} {}", hms(ms), label)
            })
            .collect();
        format!(
            "Lips audiobook | chapter start {} | paragraphs: {}",
            hms(0),
            lines.join(", ")
        )
    } else {
        String::new()
    };

    let artist = book_author.unwrap_or_else(|| "Unknown author".into());
    match format {
        ExportFormat::Mp3 => {
            let bytes = encode_mp3(&samples, sample_rate, &chapter_title, &artist, &markers)?;
            std::fs::write(&out_path, &bytes).map_err(|e| format!("write mp3: {e}"))?;
        }
        ExportFormat::Wav => {
            encode_wav(&samples, sample_rate, &out_path)?;
        }
    }

    let bytes = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(ExportResult {
        path: out_path.to_string_lossy().to_string(),
        bytes,
        duration_ms,
        segments: rows.len(),
    })
}

fn hms(ms: u64) -> String {
    let total = ms / 1000;
    format!("{:02}:{:02}:{:02}", total / 3600, (total % 3600) / 60, total % 60)
}

fn gap_from_settings(conn: &Connection) -> u32 {
    conn.query_row(
        "SELECT value FROM settings WHERE key = 'export_gap_ms'",
        [],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|v| v.parse().ok())
    .unwrap_or(500)
}

#[tauri::command]
pub async fn app_data_dir(app: tauri::AppHandle) -> CmdResult<String> {
    let dir = app_data(&app)?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn export_chapter_audio(
    db: State<'_, Db>,
    data_dir: String,
    chapter_id: String,
    format: String,
) -> CmdResult<ExportResult> {
    let export_format = ExportFormat::parse(&format)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let gap = gap_from_settings(&conn);
    let started = std::time::Instant::now();
    let result = export_chapter(Path::new(&data_dir), &conn, &chapter_id, export_format, gap);
    match &result {
        Ok(export) => logging::with_context(
            Level::Notice,
            "lips::export",
            "chapter exported",
            serde_json::json!({
                "chapterId": chapter_id, "format": format, "path": export.path,
                "bytes": export.bytes, "durationMs": export.duration_ms,
                "segments": export.segments, "elapsedMs": started.elapsed().as_millis() as u64,
            }),
        ),
        Err(err) => logging::with_context(
            Level::Error,
            "lips::export",
            "chapter export failed",
            serde_json::json!({ "chapterId": chapter_id, "format": format, "error": err }),
        ),
    }
    result
}

/// Exports every chapter of a book into its export folder, one file each.
#[tauri::command]
pub async fn export_book_audio(
    db: State<'_, Db>,
    data_dir: String,
    book_id: String,
    format: String,
) -> CmdResult<Vec<ExportResult>> {
    let export_format = ExportFormat::parse(&format)?;
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let gap = gap_from_settings(&conn);
    let chapter_ids: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT id FROM chapters WHERE book_id = ?1 ORDER BY idx ASC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([&book_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    let mut out = Vec::new();
    for id in chapter_ids {
        match export_chapter(Path::new(&data_dir), &conn, &id, export_format, gap) {
            Ok(result) => out.push(result),
            // A chapter with no audio yet is skipped, not fatal.
            Err(err) if err.starts_with("nothing to export") => {
                logging::with_context(
                    Level::Debug,
                    "lips::export",
                    "chapter skipped: no audio",
                    serde_json::json!({ "chapterId": id }),
                );
                let _ = err;
            }
            Err(err) => {
                logging::with_context(
                    Level::Error,
                    "lips::export",
                    "book export failed",
                    serde_json::json!({ "bookId": book_id, "chapterId": id, "error": err }),
                );
                return Err(err);
            }
        }
    }
    if out.is_empty() {
        return Err("nothing to export: no chapter of this book has audio yet".into());
    }
    logging::with_context(
        Level::Notice,
        "lips::export",
        "book exported",
        serde_json::json!({
            "bookId": book_id, "format": format, "chapters": out.len(),
            "bytes": out.iter().map(|r| r.bytes).sum::<u64>(),
        }),
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lips-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_test_wav(path: &Path, seconds: f32, sample_rate: u32) {
        let count = (seconds * sample_rate as f32) as usize;
        let samples: Vec<f32> = (0..count)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / sample_rate as f32).sin() * 0.3)
            .collect();
        crate::engine::audio::write_wav_16(path, &samples, sample_rate).unwrap();
    }

    #[test]
    fn sanitizes_file_names() {
        assert_eq!(sanitize_filename("Bab 1: Awal/Cerita?"), "Bab 1_ Awal_Cerita_");
        assert_eq!(sanitize_filename("   "), "Untitled");
        assert_eq!(sanitize_filename("..."), "Untitled");
    }

    #[test]
    fn hms_formats_offsets() {
        assert_eq!(hms(0), "00:00:00");
        assert_eq!(hms(61_000), "00:01:01");
        assert_eq!(hms(3_723_000), "01:02:03");
    }

    #[test]
    fn resamples_linearly() {
        let samples = vec![0.0, 0.5, 1.0, 0.5];
        let out = resample(&samples, 4, 8);
        assert_eq!(out.len(), 8);
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[2] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn exports_done_segments_to_mp3_and_wav() {
        let dir = temp_dir("chapter");
        let audio_dir = dir.join("audio/ch1");
        std::fs::create_dir_all(&audio_dir).unwrap();
        write_test_wav(&audio_dir.join("0.wav"), 0.25, 22050);
        write_test_wav(&audio_dir.join("1.wav"), 0.25, 22050);

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE books (id TEXT PRIMARY KEY, title TEXT NOT NULL, author TEXT);
             CREATE TABLE chapters (id TEXT PRIMARY KEY, book_id TEXT NOT NULL, title TEXT NOT NULL);
             CREATE TABLE segments (idx INTEGER, audio_path TEXT, status TEXT, chapter_id TEXT);
             CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO books VALUES ('b1', 'Novel Uji', 'Penulis');
             INSERT INTO chapters VALUES ('ch1', 'b1', 'Bab 1');
             INSERT INTO segments VALUES (0, 'audio/ch1/0.wav', 'done', 'ch1');
             INSERT INTO segments VALUES (1, 'audio/ch1/1.wav', 'done', 'ch1');",
        )
        .unwrap();

        let mp3 = export_chapter(&dir, &conn, "ch1", ExportFormat::Mp3, 200).unwrap();
        assert!(mp3.path.ends_with("Bab 1.mp3"));
        assert!(mp3.bytes > 0);
        assert_eq!(mp3.segments, 2);
        // 0.5 s of speech + one 200 ms gap
        assert!(mp3.duration_ms >= 600, "duration {}", mp3.duration_ms);
        let head = std::fs::read(&mp3.path).unwrap();
        assert_eq!(&head[0..3], b"ID3", "mp3 starts with an ID3 tag");

        let wav = export_chapter(&dir, &conn, "ch1", ExportFormat::Wav, 0).unwrap();
        assert!(wav.path.ends_with("Bab 1.wav"));
        let reader = hound::WavReader::open(&wav.path).unwrap();
        assert_eq!(reader.spec().sample_rate, 22050);
        assert_eq!(reader.spec().channels, 1);
    }

    #[test]
    fn export_refuses_empty_chapter() {
        let dir = temp_dir("empty");
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE books (id TEXT PRIMARY KEY, title TEXT NOT NULL, author TEXT);
             CREATE TABLE chapters (id TEXT PRIMARY KEY, book_id TEXT NOT NULL, title TEXT NOT NULL);
             CREATE TABLE segments (idx INTEGER, audio_path TEXT, status TEXT, chapter_id TEXT);
             INSERT INTO books VALUES ('b1', 'x', NULL);
             INSERT INTO chapters VALUES ('ch1', 'b1', 'Bab 1');",
        )
        .unwrap();
        let err = export_chapter(&dir, &conn, "ch1", ExportFormat::Mp3, 0).unwrap_err();
        assert!(err.contains("nothing to export"), "{err}");
    }

    #[test]
    fn rejects_unknown_format() {
        assert!(ExportFormat::parse("ogg").is_err());
        assert_eq!(ExportFormat::parse("mp3").unwrap().ext(), "mp3");
        assert_eq!(ExportFormat::parse("wav").unwrap().ext(), "wav");
    }
}
