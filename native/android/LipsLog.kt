package com.lips.audiobook

import android.content.Context
import android.database.sqlite.SQLiteDatabase
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/**
 * Structured logger for the native Android side.
 *
 * Writes JSON Lines to `<app files dir>/logs/lips-native.log` (always, no
 * dependency on the database) and also inserts into the shared `app_logs`
 * table when the DB file is reachable, so the Logs page and the export
 * command see the native events in the same timeline as Rust and JS.
 *
 * Levels follow RFC 5424 severities: emerg 0, alert 1, crit 2, error 3,
 * warn 4, notice 5, info 6, debug 7.
 */
object LipsLog {
  private val severityMap = mapOf(
    "emerg" to 0, "alert" to 1, "crit" to 2, "error" to 3,
    "warn" to 4, "notice" to 5, "info" to 6, "debug" to 7,
  )
  private var minSeverity: Int = 6 // info by default
  private val fileFormat = SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", Locale.US).apply {
    timeZone = TimeZone.getTimeZone("UTC")
  }
  private val sessionId: String by lazy {
    val stamp = SimpleDateFormat("yyyyMMdd'T'HHmmss", Locale.US).apply {
      timeZone = TimeZone.getTimeZone("UTC")
    }.format(Date())
    "$stamp-${java.util.UUID.randomUUID().toString().substring(0, 8)}"
  }
  private var seq: Long = 0

  fun setMinLevel(level: String) {
    minSeverity = severityMap[level.lowercase()] ?: 6
  }

  fun log(context: Context?, level: String, target: String, message: String, details: Map<String, Any?>? = null) {
    logInternal(context, level, target, message, details, writeFile = true)
  }

  /** Writes only into the shared DB table (used for entries mirrored from JS,
   *  whose file/Rust side is already handled by the backend logger). */
  fun logToDbOnly(context: Context?, level: String, target: String, message: String, details: Map<String, Any?>? = null) {
    logInternal(context, level, target, message, details, writeFile = false)
  }

  private fun logInternal(
    context: Context?,
    level: String,
    target: String,
    message: String,
    details: Map<String, Any?>?,
    writeFile: Boolean,
  ) {
    val normalized = if (level.lowercase() in severityMap) level.lowercase() else "info"
    val severity = severityMap[normalized] ?: 6
    if (severity > minSeverity) return
    val now = System.currentTimeMillis()
    val ctxJson = buildContextJson(details)
    val line = buildLine(now, normalized, severity, target, message, ctxJson)

    // 1. File log (durable even if the DB is locked). Written next to the
    //    Rust log (`<appData>/logs/lips.log`) so one folder holds the whole
    //    process timeline.
    if (writeFile) {
      try {
        val appData = context?.let { File(it.filesDir, LipsDb.BUNDLE_ID) }
        val dir = if (appData != null && appData.exists()) File(appData, "logs") else File(context?.filesDir ?: return, "logs")
        if (!dir.exists()) dir.mkdirs()
        val file = File(dir, "lips-native.log")
        if (file.length() > 5L * 1024 * 1024) {
          val old = File(dir, "lips-native.log.1")
          if (old.exists()) old.delete()
          file.renameTo(old)
        }
        file.appendText(line + "\n")
      } catch (_: Exception) {
      }
    }

    // 2. Shared DB table (best effort; same ring as Rust/JS logs).
    if (context != null) {
      try {
        val dbFile = findDb(context)
        if (dbFile != null) {
          val db = SQLiteDatabase.openDatabase(dbFile.absolutePath, null, SQLiteDatabase.OPEN_READWRITE)
          try {
            db.execSQL(
              "CREATE TABLE IF NOT EXISTS app_logs (" +
                "id INTEGER PRIMARY KEY, ts_ms INTEGER NOT NULL, level TEXT NOT NULL, " +
                "severity INTEGER NOT NULL, source TEXT NOT NULL, target TEXT NOT NULL, " +
                "message TEXT NOT NULL, context TEXT, session_id TEXT NOT NULL DEFAULT '')"
            )
            val id = nextId(now)
            db.execSQL(
              "INSERT OR REPLACE INTO app_logs (id, ts_ms, level, severity, source, target, message, context, session_id) " +
                "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
              arrayOf<Any?>(id, now, normalized, severity, if (writeFile) "android" else "frontend", target, message, ctxJson ?: "", sessionId)
            )
            val count = db.rawQuery("SELECT COUNT(*) FROM app_logs", null).use { c ->
              if (c.moveToFirst()) c.getLong(0) else 0L
            }
            if (count > 5000) {
              db.execSQL(
                "DELETE FROM app_logs WHERE id IN (SELECT id FROM app_logs ORDER BY ts_ms ASC, id ASC LIMIT ?)",
                arrayOf<Any>(count - 5000)
              )
            }
          } finally {
            try { db.close() } catch (_: Exception) {}
          }
        }
      } catch (_: Exception) {
      }
    }
  }

  private var lastId: Long = 0
  private fun nextId(now: Long): Long {
    val base = now shl 20
    val candidate = base or (seq++ and 0xFFFFF)
    lastId = maxOf(lastId + 1, candidate)
    return lastId
  }

  private fun buildContextJson(details: Map<String, Any?>?): String? {
    if (details == null || details.isEmpty()) return null
    return try {
      val obj = JSONObject()
      for ((k, v) in details) obj.put(k, if (v == null) JSONObject.NULL else v)
      obj.toString()
    } catch (_: Exception) {
      null
    }
  }

  private fun buildLine(
    tsMs: Long, level: String, severity: Int, target: String, message: String, ctxJson: String?
  ): String {
    val obj = JSONObject()
    obj.put("ts", fileFormat.format(Date(tsMs)))
    obj.put("tsMs", tsMs)
    obj.put("level", level)
    obj.put("severity", severity)
    obj.put("source", "android")
    obj.put("target", target)
    obj.put("message", message)
    obj.put("sessionId", sessionId)
    if (ctxJson != null) obj.put("context", JSONObject(ctxJson)) else obj.put("context", JSONObject.NULL)
    return obj.toString()
  }

  /** Shallow search for lips.db under the app files dir (Tauri nests it). */
  private fun findDb(context: Context): File? = LipsDb.findDb(context)
}
