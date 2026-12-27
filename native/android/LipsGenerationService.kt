package com.lips.audiobook

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.database.sqlite.SQLiteDatabase
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager

/**
 * Foreground service for chapter generation.
 *
 * It is independent from playback: its own notification (with a live progress
 * bar, chronometer, ETA and paragraph counts), its own WakeLock and its own DB
 * polling. Generation therefore keeps running with the screen off even when
 * nothing is playing.
 *
 * Declared with foregroundServiceType="dataSync" (allowed to be started while
 * the app is in the background, unlike mediaPlayback).
 */
class LipsGenerationService : Service() {
  companion object {
    const val ACTION_START = "com.lips.audiobook.GEN_START"
    const val ACTION_STOP = "com.lips.audiobook.GEN_STOP"
    const val CHANNEL_ID = "lips_generation"
    const val NOTIFICATION_ID = 43

    @Volatile var isRunning: Boolean = false

    /** Latest progress snapshot, readable from the bridge without binding. */
    @Volatile var lastProgress: Progress? = null

    fun startIntent(ctx: Context, chapterId: String, manual: Boolean = false): Intent =
      Intent(ctx, LipsGenerationService::class.java)
        .setAction(ACTION_START)
        .putExtra("chapterId", chapterId)
        .putExtra("manual", manual)

    fun stopIntent(ctx: Context): Intent =
      Intent(ctx, LipsGenerationService::class.java).setAction(ACTION_STOP)
  }

  /** Snapshot shared with the JS bridge. */
  data class Progress(
    val done: Int,
    val total: Int,
    val chapterId: String,
    val failed: Int,
    val elapsedMs: Long,
    val etaMs: Long,
  )

  private data class Snapshot(
    val done: Int,
    val failed: Int,
    val skipped: Int,
    val total: Int,
    val currentIdx: Int,
    val currentText: String,
    val chapterTitle: String?,
    val running: Boolean,
  )

  /** When this service session started: the chronometer/elapsed origin. */
  private val sessionStartedAt: Long = System.currentTimeMillis()

  private val handler = Handler(Looper.getMainLooper())
  private var wakeLock: PowerManager.WakeLock? = null
  private var chapterId: String? = null
  private var foregroundStarted = false
  /** Manual (single-paragraph) sessions stay alive until stopped from the UI. */
  private var manual: Boolean = false

  /** Progress when this service started: the ETA baseline. */
  private var baselineProcessed: Int = -1
  private var baselineAt: Long = 0L

  private var lastSnapshot: Snapshot? = null
  private var lastBody: String = ""

  private val pollRunnable = object : Runnable {
    override fun run() {
      try {
        poll()
      } catch (_: Exception) {
      }
      handler.postDelayed(this, 2000)
    }
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    isRunning = true
    LipsLog.log(this, "notice", "lips::generation", "generation service created")
    val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
    wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Lips::Generation")
    createChannel()
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_STOP -> {
        LipsLog.log(this, "notice", "lips::generation", "generation service stop requested")
        stopSelf()
        return START_NOT_STICKY
      }
      else -> {
        chapterId = intent?.getStringExtra("chapterId") ?: chapterId
        manual = intent?.getBooleanExtra("manual", false) ?: manual
        LipsLog.log(this, "notice", "lips::generation", "generation service started", mapOf(
          "chapterId" to chapterId, "manual" to manual))
      }
    }
    acquireWakeLock()
    ensureForeground()
    handler.removeCallbacks(pollRunnable)
    handler.post(pollRunnable)
    return START_STICKY
  }

  override fun onDestroy() {
    isRunning = false
    lastProgress = null
    handler.removeCallbacks(pollRunnable)
    releaseWakeLock()
    LipsLog.log(this, "notice", "lips::generation", "generation service destroyed")
    super.onDestroy()
  }

  override fun onTaskRemoved(rootIntent: Intent?) {
    LipsLog.log(this, "notice", "lips::generation", "task removed while generating", mapOf(
      "chapterId" to chapterId))
    super.onTaskRemoved(rootIntent)
  }

  private fun acquireWakeLock() {
    try {
      val wl = wakeLock ?: return
      if (!wl.isHeld) {
        wl.acquire(60 * 60 * 1000L)
        LipsLog.log(this, "debug", "lips::generation", "generation wake lock acquired")
      }
    } catch (e: Exception) {
      LipsLog.log(this, "warn", "lips::generation", "wake lock acquire failed", mapOf("error" to e.toString()))
    }
  }

  private fun releaseWakeLock() {
    try {
      if (wakeLock?.isHeld == true) wakeLock?.release()
    } catch (_: Exception) {}
  }

  private fun createChannel() {
    val manager = getSystemService(NotificationManager::class.java)
    if (manager.getNotificationChannel(CHANNEL_ID) == null) {
      manager.createNotificationChannel(
        NotificationChannel(CHANNEL_ID, "Generation", NotificationManager.IMPORTANCE_LOW)
      )
    }
  }

  private fun ensureForeground() {
    if (foregroundStarted) {
      refreshNotification()
      return
    }
    val notification = buildNotification()
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
    } else {
      startForeground(NOTIFICATION_ID, notification)
    }
    foregroundStarted = true
  }

  private fun refreshNotification() {
    try {
      getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, buildNotification())
    } catch (_: Exception) {}
  }

  // ---------- notification ----------

  private fun buildNotification(): Notification {
    val snap = lastSnapshot
    val processed = (snap?.done ?: 0) + (snap?.failed ?: 0)
    val total = snap?.total ?: 0
    val startedAt = sessionStartedAt
    val elapsed = (System.currentTimeMillis() - startedAt).coerceAtLeast(0L)
    val remaining = (total - processed).coerceAtLeast(0)

    val body = if (snap == null || total == 0) {
      "Reading chapter…"
    } else {
      buildString {
        append("$processed/$total paragraphs")
        append(" · ").append(shortDuration(elapsed)).append(" elapsed")
        if (remaining > 0) {
          val eta = estimateEta(snap)
          if (eta > 0) append(" · ~").append(shortDuration(eta)).append(" left")
          else append(" · estimating…")
        } else {
          append(" · finishing…")
        }
      }
    }

    val bigText = buildString {
      if (snap != null && total > 0) {
        append("$processed of $total paragraphs done")
        append('\n')
        if (snap.failed > 0) append("${snap.failed} failed · ")
        append("$remaining remaining")
        append('\n')
        append("Elapsed ").append(shortDuration(elapsed))
        val eta = estimateEta(snap)
        if (eta > 0) append(" · about ").append(shortDuration(eta)).append(" left")
        val perParagraph = averageMs(snap)
        if (perParagraph > 0) {
          append('\n')
          append("Average ").append(shortDuration(perParagraph)).append(" per paragraph")
        }
        if (snap.currentIdx >= 0) {
          append('\n')
          append("Now: paragraph ").append(snap.currentIdx + 1)
          val snippet = snap.currentText.trim()
          if (snippet.isNotEmpty()) append(" — ").append(snippet.take(120))
        }
      } else {
        append("Reading chapter…")
      }
    }

    val builder = Notification.Builder(this, CHANNEL_ID)
      .setSmallIcon(android.R.drawable.stat_sys_download)
      .setContentTitle(snap?.chapterTitle?.takeIf { it.isNotBlank() } ?: "Generating audiobook")
      .setContentText(body)
      .setStyle(Notification.BigTextStyle().bigText(bigText))
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setShowWhen(true)
      .setWhen(startedAt)
      .setUsesChronometer(true)
      .setProgress(total.coerceAtLeast(0), processed.coerceAtLeast(0), total <= 0)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      builder.setShowBadge(false)
    }
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      @Suppress("DEPRECATION")
      builder.setDefaults(0)
    }
    // Tapping the notification opens the app; the stop action cancels the job.
    try {
      val open = PendingIntent.getActivity(
        this, 0,
        packageManager.getLaunchIntentForPackage(packageName),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
      )
      builder.setContentIntent(open)
    } catch (_: Exception) {}
    try {
      val stop = PendingIntent.getService(
        this, 1, stopIntent(this),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
      )
      builder.addAction(
        Notification.Action.Builder(android.R.drawable.ic_menu_close_clear_cancel, "Stop", stop).build()
      )
    } catch (_: Exception) {}
    return builder.build()
  }

  /** ms per paragraph measured since this service started (0 = unknown). */
  private fun averageMs(snap: Snapshot): Long {
    if (baselineProcessed < 0) return 0
    val processedSinceStart = (snap.done + snap.failed) - baselineProcessed
    if (processedSinceStart <= 0) return 0
    val elapsed = (System.currentTimeMillis() - baselineAt).coerceAtLeast(0L)
    return elapsed / processedSinceStart
  }

  private fun estimateEta(snap: Snapshot): Long {
    val average = averageMs(snap)
    if (average <= 0) return 0
    val remaining = (snap.total - (snap.done + snap.failed)).coerceAtLeast(0)
    return average * remaining
  }

  /** "42s", "7m 12s", "1h 04m". */
  private fun shortDuration(ms: Long): String {
    val totalSeconds = (ms / 1000).coerceAtLeast(0)
    val hours = totalSeconds / 3600
    val minutes = (totalSeconds % 3600) / 60
    val seconds = totalSeconds % 60
    return when {
      hours > 0 -> String.format("%dh %02dm", hours, minutes)
      minutes > 0 -> "${minutes}m ${seconds}s"
      else -> "${seconds}s"
    }
  }

  // ---------- DB polling: progress of the running chapter job ----------

  private fun poll() {
    val db = LipsDb.open(this) ?: run {
      // DB not reachable yet: keep the indeterminate state but say so.
      lastSnapshot = null
      lastProgress = null
      if (lastBody != "no-db") {
        lastBody = "no-db"
        refreshNotification()
      }
      return
    }
    try {
      val chapter = chapterId ?: latestRunningChapter(db)
      if (chapter == null) {
        LipsLog.log(this, "info", "lips::generation", "no running job found, stopping service")
        stopSelf()
        return
      }
      chapterId = chapter
      val snap = snapshot(db, chapter)
      lastSnapshot = snap
      lastProgress = Progress(
        done = snap.done,
        total = snap.total,
        chapterId = chapter,
        failed = snap.failed,
        elapsedMs = (System.currentTimeMillis() - sessionStartedAt).coerceAtLeast(0L),
        etaMs = estimateEta(snap),
      )
      if (baselineProcessed < 0) {
        baselineProcessed = snap.done + snap.failed
        baselineAt = System.currentTimeMillis()
        LipsLog.log(this, "debug", "lips::generation", "eta baseline", mapOf(
          "processed" to baselineProcessed, "total" to snap.total))
      }
      // Refresh on any visible change (the chronometer ticks on its own).
      val body = "${snap.done}/${snap.failed}/${snap.total}/${snap.currentIdx}"
      if (body != lastBody) {
        lastBody = body
        refreshNotification()
        LipsLog.log(this, "debug", "lips::generation", "progress", mapOf(
          "chapterId" to chapter, "done" to snap.done, "failed" to snap.failed,
          "total" to snap.total, "currentIdx" to snap.currentIdx))
      }
      // A chapter job ends when its `jobs` row stops being "running". A
      // single-paragraph session has no jobs row at all, so it is only
      // stopped from the UI (manual=true).
      if (!snap.running && !manual) {
        LipsLog.log(this, "notice", "lips::generation", "job finished, stopping service", mapOf(
          "chapterId" to chapter, "done" to snap.done, "total" to snap.total))
        stopSelf()
      }
    } catch (_: Exception) {
    } finally {
      try { db.close() } catch (_: Exception) {}
    }
  }

  private fun snapshot(db: SQLiteDatabase, chapter: String): Snapshot {
    var done = 0
    var failed = 0
    var skipped = 0
    var total = 0
    var currentIdx = -1
    var currentText = ""
    db.rawQuery(
      "SELECT idx, status, text FROM segments WHERE chapter_id = ? ORDER BY idx ASC",
      arrayOf(chapter)
    ).use { c ->
      while (c.moveToNext()) {
        total++
        val idx = c.getInt(0)
        when (c.getString(1)) {
          "done" -> done++
          "error" -> failed++
          "skipped" -> skipped++
          "generating" -> {
            currentIdx = idx
            currentText = c.getString(2) ?: ""
          }
        }
      }
    }
    val title: String? = try {
      db.rawQuery("SELECT title FROM chapters WHERE id = ?", arrayOf(chapter)).use { c ->
        if (c.moveToFirst()) c.getString(0) else null
      }
    } catch (_: Exception) {
      null
    }
    val running: Boolean = try {
      db.rawQuery(
        "SELECT status FROM jobs WHERE chapter_id = ? ORDER BY started_at DESC LIMIT 1",
        arrayOf(chapter)
      ).use { c -> c.moveToFirst() && c.getString(0) == "running" }
    } catch (_: Exception) {
      false
    }
    return Snapshot(
      done = done,
      failed = failed,
      skipped = skipped,
      total = total,
      currentIdx = currentIdx,
      currentText = currentText,
      chapterTitle = title,
      running = running,
    )
  }

  private fun latestRunningChapter(db: SQLiteDatabase): String? {
    return try {
      db.rawQuery(
        "SELECT chapter_id FROM jobs WHERE status = 'running' ORDER BY started_at DESC LIMIT 1",
        null
      ).use { c -> if (c.moveToFirst()) c.getString(0) else null }
    } catch (_: Exception) {
      null
    }
  }
}
