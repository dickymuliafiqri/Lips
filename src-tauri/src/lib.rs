pub mod commands;

use commands::{Db, MIGRATION_DESCRIPTION, MIGRATION_VERSION, SCHEMA};
use tauri::Manager;
use tauri_plugin_sql::{Migration, MigrationKind};

pub const DB_URL: &str = "sqlite:lips.db";

fn sql_migrations() -> Vec<Migration> {
    vec![Migration {
        version: MIGRATION_VERSION,
        description: MIGRATION_DESCRIPTION,
        sql: SCHEMA,
        kind: MigrationKind::Up,
    }]
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_sql::Builder::default()
                .add_migrations(DB_URL, sql_migrations())
                .build(),
        )
        .setup(|app| {
            let conn = commands::open_database(app)?;
            app.manage(Db(std::sync::Mutex::new(conn)));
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lips");
}
