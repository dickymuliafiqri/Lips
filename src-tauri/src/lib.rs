pub mod commands;
pub mod engine;
pub mod engine_commands;
pub mod export_commands;

use commands::{Db, MIGRATION_DESCRIPTION, SCHEMA, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V6};
use engine::EngineLoader;
use tauri::Manager;
use tauri_plugin_sql::{Migration, MigrationKind};

pub const DB_URL: &str = "sqlite:lips.db";

fn sql_migrations() -> Vec<Migration> {
    vec![
        Migration {
            version: 1,
            description: MIGRATION_DESCRIPTION,
            sql: SCHEMA,
            kind: MigrationKind::Up,
        },
        Migration {
            version: 2,
            description: "generation control, playback state",
            sql: SCHEMA_V2,
            kind: MigrationKind::Up,
        },
        Migration {
            version: 3,
            description: "per-segment effort",
            sql: SCHEMA_V3,
            kind: MigrationKind::Up,
        },
        Migration {
            version: 4,
            description: "volumes",
            sql: SCHEMA_V4,
            kind: MigrationKind::Up,
        },
        Migration {
            version: 5,
            description: "word timings",
            sql: crate::commands::SCHEMA_V5,
            kind: MigrationKind::Up,
        },
        Migration {
            version: 6,
            description: "chapter playback spots",
            sql: SCHEMA_V6,
            kind: MigrationKind::Up,
        },
    ]
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_sql::Builder::default()
                .add_migrations(DB_URL, sql_migrations())
                .build(),
        );
    builder
        .setup(|app| {
            let conn = commands::open_database(app)?;
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("app data dir: {e}"))?;
            let audio_dir = engine::store::audio_root(&data_dir);
            std::fs::create_dir_all(&audio_dir)
                .map_err(|e| format!("create audio dir {}: {e}", audio_dir.display()))?;
            app.asset_protocol_scope()
                .allow_directory(&data_dir, true)
                .map_err(|e| format!("asset scope: {e}"))?;
            app.manage(Db(std::sync::Arc::new(std::sync::Mutex::new(conn))));
            app.manage(commands::GenerationGate::default());
            app.manage(std::sync::Arc::new(EngineLoader::new(engine::EngineRegistry::builtin())));
            app.manage(std::sync::Arc::new(engine_commands::DownloadState::default()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_books,
            commands::create_book,
            commands::get_book,
            commands::list_chapters,
            commands::create_chapter,
            commands::get_chapter,
            commands::list_segments,
            commands::update_book,
            commands::delete_book,
            commands::update_volume,
            commands::delete_volume,
            commands::update_chapter,
            commands::delete_chapter,
            commands::create_segment,
            commands::update_segment,
            commands::delete_segment,
            commands::get_chapter_spots,
            commands::save_chapter_spot,
            commands::clear_chapter_spot,
            commands::list_volumes,
            commands::get_volume,
            commands::create_volume,
            commands::list_volume_chapters,
            engine_commands::list_catalog,
            engine_commands::list_installed_engines,
            engine_commands::download_engine,
            engine_commands::cancel_download,
            engine_commands::delete_engine,
            engine_commands::set_default_engine,
            engine_commands::get_setup_state,
            engine_commands::set_setup_done,
            engine_commands::synth_segment,
            engine_commands::set_segment_status,
            engine_commands::get_segment_effort,
            engine_commands::read_segment_audio,
            engine_commands::segment_audio_path,
            engine_commands::get_setting,
            engine_commands::get_settings,
            engine_commands::set_setting,
            engine_commands::generate_chapter,
            engine_commands::get_generation_status,
            engine_commands::stop_generation,
            engine_commands::skip_segment,
            engine_commands::update_segment_options,
            engine_commands::update_chapter_options,
            engine_commands::get_playback_state,
            engine_commands::save_playback_state,
            export_commands::export_chapter_audio,
            export_commands::export_book_audio,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lips");
}
