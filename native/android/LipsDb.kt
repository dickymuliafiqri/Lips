package com.lips.audiobook

import android.content.Context
import android.database.sqlite.SQLiteDatabase
import java.io.File

/**
 * Locates the app's data files from native code.
 *
 * Tauri resolves `app_config_dir()`/`app_data_dir()` to
 * `<filesDir>/<bundle identifier>` on Android (PathPlugin.getConfigDir →
 * activity.dataDir). Everything therefore lives under
 * `<filesDir>/com.lips.audiobook/` and relative audio paths such as
 * `audio/<chapter>/<idx>.wav` must be resolved against that directory, not
 * against filesDir itself.
 */
object LipsDb {
  const val BUNDLE_ID = "com.lips.audiobook"

  private var cachedDb: File? = null

  /** Root directories that relative paths can be based on, most specific first. */
  fun baseDirs(context: Context?): List<File> {
    val ctx = context ?: return emptyList()
    val dirs = mutableListOf<File>()
    try { dirs.add(File(ctx.filesDir, BUNDLE_ID)) } catch (_: Exception) {}
    try { dirs.add(ctx.filesDir) } catch (_: Exception) {}
    try { ctx.getExternalFilesDir(null)?.let { dirs.add(it) } } catch (_: Exception) {}
    return dirs.distinct()
  }

  fun findDb(context: Context?): File? {
    cachedDb?.takeIf { it.exists() }?.let { return it }
    for (dir in baseDirs(context)) {
      val direct = File(dir, "lips.db")
      if (direct.exists()) {
        cachedDb = direct
        return direct
      }
    }
    // Fallback: shallow search (older installs may nest differently).
    for (dir in baseDirs(context)) {
      search(dir, 0)?.let {
        cachedDb = it
        return it
      }
    }
    return null
  }

  fun open(context: Context?): SQLiteDatabase? {
    val file = findDb(context) ?: return null
    return try {
      SQLiteDatabase.openDatabase(file.absolutePath, null, SQLiteDatabase.OPEN_READWRITE)
    } catch (_: Exception) {
      cachedDb = null
      null
    }
  }

  /** Resolves a stored `audio_path` (relative or absolute) to an existing file. */
  fun resolveAudioFile(context: Context?, rel: String): File? {
    if (rel.isEmpty()) return null
    if (rel.startsWith("/")) {
      val f = File(rel)
      return if (f.exists()) f else null
    }
    for (base in baseDirs(context)) {
      val f = File(base, rel)
      if (f.exists()) return f
    }
    return null
  }

  private fun search(dir: File, depth: Int): File? {
    if (depth > 3) return null
    val children = try { dir.listFiles() } catch (_: Exception) { null } ?: return null
    for (child in children) {
      if (child.isFile && child.name == "lips.db") return child
      if (child.isDirectory && child.name !in setOf("audio", "engines", "logs", "cache")) {
        search(child, depth + 1)?.let { return it }
      }
    }
    return null
  }
}
