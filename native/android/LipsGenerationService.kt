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
 * It is independent from playback: its own notification (with a progress bar),
 * its own WakeLock and its own DB polling. Generation therefore keeps running
 * with the screen off even when nothing is playing.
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

  data class Progress(val done: Int, val total: Int, val chapterId: String)  private val handler = Handler(Looper.getMainLooper())
  private var wakeLock: PowerManager.WakeLock? = null
  private var chapterId: String? = null
  private var lastDone: Int = -1
  private var lastTotal: Int = -1
  private var foregroundStarted = false
  private var trackedIds: Set<String> = emptySet()
  /** Manual (single-paragraph) sessions stay alive until stopped from the UI. */
  private var manual: Boolean = false

  fun progress(): Progress {
    val done = lastDone.coerceAtLeast(0)
    val total = lastTotal.coerceAtLeast(0)
    return Progress(done, total, chapterId ?: "")
  }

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
    handler.postDelayed(pollRunnable, 500)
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

  private fun buildNotification(): Notification {
    val (done, total) = lastDone to lastTotal
    val text = if (total > 0) "$done / $total paragraphs" else "Preparing…"
    val builder = Notification.Builder(this, CHANNEL_ID)
      .setSmallIcon(android.R.drawable.stat_sys_download)
      .setContentTitle("Generating audiobook")
      .setContentText(text)
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setProgress(total.coerceAtLeast(0), done.coerceAtLeast(0), total <= 0)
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

  // ---------- DB polling: progress of the running chapter job ----------

  private fun poll() {
    val db = LipsDb.open(this) ?: return
    try {
      val chapter = chapterId ?: latestRunningChapter(db)
      if (chapter == null) {
        LipsLog.log(this, "info", "lips::generation", "no running job found, stopping service")
        stopSelf()
        return
      }
      chapterId = chapter
      val running = isGenerationRunning(db, chapter)
      val total: Int = db.rawQuery(
        "SELECT COUNT(*) FROM segments WHERE chapter_id = ?", arrayOf(chapter)
      ).use { c -> if (c.moveToFirst()) c.getInt(0) else 0 }
      val done: Int = db.rawQuery(
        "SELECT COUNT(*) FROM segments WHERE chapter_id = ? AND status = 'done'", arrayOf(chapter)
      ).use { c -> if (c.moveToFirst()) c.getInt(0) else 0 }
      if (done != lastDone || total != lastTotal) {
        lastDone = done
        lastTotal = total
        lastProgress = Progress(done, total, chapter)
        refreshNotification()
        LipsLog.log(this, "debug", "lips::generation", "progress", mapOf(
          "chapterId" to chapter, "done" to done, "total" to total))
      }
      // A chapter job ends when its `jobs` row stops being "running". A
      // single-paragraph session has no jobs row at all, so it is only
      // stopped from the UI (manual=true).
      if (!running && !manual) {
        LipsLog.log(this, "notice", "lips::generation", "job finished, stopping service", mapOf(
          "chapterId" to chapter, "done" to done, "total" to total))
        stopSelf()
      }
    } catch (_: Exception) {
    } finally {
      try { db.close() } catch (_: Exception) {}
    }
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

  private fun isGenerationRunning(db: SQLiteDatabase, chapterId: String): Boolean {
    return try {
      db.rawQuery(
        "SELECT status FROM jobs WHERE chapter_id = ? ORDER BY started_at DESC LIMIT 1",
        arrayOf(chapterId)
      ).use { c -> c.moveToFirst() && c.getString(0) == "running" }
    } catch (_: Exception) {
      false
    }
  }
}
