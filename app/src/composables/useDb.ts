import { ref } from 'vue'
import { call, isTauri } from '@/lib/tauri'

/**
 * Minimal SQLite access through tauri-plugin-sql.
 *
 * The Rust commands in stores cover the normal CRUD path; this composable is
 * here for ad-hoc queries (settings, jobs, debugging) from views.
 */
const DB_URL = 'sqlite:lips.db'
const db = ref<unknown>(null)

async function load() {
  if (!isTauri()) throw new Error('SQLite is only available inside the Tauri app')
  if (db.value) return db.value
  const Database = (await import('@tauri-apps/plugin-sql')).default
  db.value = await Database.load(DB_URL)
  return db.value
}

export function useDb() {
  async function select<T>(query: string, params: unknown[] = []): Promise<T[]> {
    const database = (await load()) as { select: (q: string, p: unknown[]) => Promise<T[]> }
    return database.select(query, params)
  }

  async function execute(query: string, params: unknown[] = []) {
    const database = (await load()) as {
      execute: (q: string, p: unknown[]) => Promise<{ rowsAffected: number; lastInsertId?: number }>
    }
    return database.execute(query, params)
  }

  return { select, execute, call }
}
