package com.lips.audiobook

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder

/**
 * Foreground service that keeps the process alive while the Rust side
 * downloads an update APK, so the download survives the screen turning off
 * or the WebView being paused. It shows a low-importance notification; the
 * UI stops it when the download finishes or fails.
 *
 * Declared with foregroundServiceType="dataSync".
 */
class LipsUpdateService : Service() {
  companion object {
    const val ACTION_START = "com.lips.audiobook.UPD_START"
    const val ACTION_STOP = "com.lips.audiobook.UPD_STOP"
    const val CHANNEL_ID = "lips_update"
    const val NOTIFICATION_ID = 44

    @Volatile var isRunning: Boolean = false
    @Volatile var statusText: String = "Downloading update…"

    fun startIntent(ctx: Context, text: String): Intent =
      Intent(ctx, LipsUpdateService::class.java)
        .setAction(ACTION_START)
        .putExtra("text", text)

    fun stopIntent(ctx: Context): Intent =
      Intent(ctx, LipsUpdateService::class.java).setAction(ACTION_STOP)
  }

  private var foregroundStarted = false

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    isRunning = true
    LipsLog.log(this, "notice", "lips::update", "update service created")
    val manager = getSystemService(NotificationManager::class.java)
    if (manager.getNotificationChannel(CHANNEL_ID) == null) {
      manager.createNotificationChannel(
        NotificationChannel(CHANNEL_ID, "App updates", NotificationManager.IMPORTANCE_LOW)
      )
    }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_STOP -> {
        stopSelf()
        return START_NOT_STICKY
      }
      else -> {
        statusText = intent?.getStringExtra("text") ?: statusText
      }
    }
    ensureForeground()
    refresh()
    return START_STICKY
  }

  override fun onDestroy() {
    isRunning = false
    LipsLog.log(this, "notice", "lips::update", "update service destroyed")
    super.onDestroy()
  }

  fun updateText(text: String) {
    statusText = text
    refresh()
  }

  private fun ensureForeground() {
    if (foregroundStarted) {
      refresh()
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

  private fun refresh() {
    try {
      getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, buildNotification())
    } catch (_: Exception) {
    }
  }

  private fun buildNotification(): Notification {
    val builder = Notification.Builder(this, CHANNEL_ID)
      .setSmallIcon(android.R.drawable.stat_sys_download)
      .setContentTitle("Lips update")
      .setContentText(statusText)
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setProgress(0, 0, true)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      @Suppress("DEPRECATION")
      builder.setDefaults(0)
    }
    return builder.build()
  }
}
