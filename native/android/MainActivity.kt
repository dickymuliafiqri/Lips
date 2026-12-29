package com.lips.audiobook

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  private var bridgeInstalled = false
  private val mainHandler = Handler(Looper.getMainLooper())

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    LipsLog.log(this, "notice", "lips::activity", "MainActivity created", mapOf(
      "sdk" to Build.VERSION.SDK_INT,
      "model" to Build.MODEL,
      "manufacturer" to Build.MANUFACTURER,
      "appVersion" to (try { packageManager.getPackageInfo(packageName, 0).versionName } catch (_: Exception) { "?" }),
    ))
    // The Tauri WebView is created by Rust shortly after onCreate; retry
    // installing the JS bridge until it appears in the view hierarchy.
    tryInstallBridge(0)
  }

  private fun tryInstallBridge(attempt: Int) {
    if (bridgeInstalled) return
    val webView = findWebView(window.decorView)
    if (webView != null) {
      webView.addJavascriptInterface(NativeBridge(this), "LipsNative")
      bridgeInstalled = true
      LipsLog.log(this, "notice", "lips::activity", "JS bridge installed", mapOf("attempt" to attempt))
      return
    }
    if (attempt < 33) {
      mainHandler.postDelayed({ tryInstallBridge(attempt + 1) }, 300)
    } else {
      LipsLog.log(this, "error", "lips::activity", "JS bridge could not be installed: WebView not found")
    }
  }

  private fun findWebView(view: View): WebView? {
    if (view is WebView) return view
    if (view is ViewGroup) {
      for (i in 0 until view.childCount) {
        findWebView(view.getChildAt(i))?.let { return it }
      }
    }
    return null
  }

  // ---------- playback keep-alive ----------

  fun startKeepAlive(text: String) {
    LipsLog.log(this, "info", "lips::activity", "starting playback service", mapOf("text" to text))
    val intent = LipsMediaService.startIntent(this, text)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      startForegroundService(intent)
    } else {
      startService(intent)
    }
    NativePlayerManager.setStatusText(text)
  }

  fun stopKeepAlive() {
    LipsLog.log(this, "info", "lips::activity", "stopping playback service")
    stopService(Intent(this, LipsMediaService::class.java))
  }

  // ---------- generation keep-alive (independent service) ----------

  fun startGenerationService(chapterId: String, manual: Boolean = false) {
    LipsLog.log(this, "notice", "lips::activity", "starting generation service", mapOf(
      "chapterId" to chapterId, "manual" to manual))
    val intent = LipsGenerationService.startIntent(this, chapterId, manual)
    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        startForegroundService(intent)
      } else {
        startService(intent)
      }
    } catch (e: Exception) {
      LipsLog.log(this, "error", "lips::activity", "failed to start generation service", mapOf(
        "error" to (e.message ?: e.toString())))
    }
  }

  fun stopGenerationService() {
    LipsLog.log(this, "info", "lips::activity", "stopping generation service")
    try {
      stopService(Intent(this, LipsGenerationService::class.java))
    } catch (_: Exception) {}
  }

  // ---------- app updates ----------

  fun startUpdateService(text: String) {
    try {
      val intent = LipsUpdateService.startIntent(this, text)
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        startForegroundService(intent)
      } else {
        startService(intent)
      }
    } catch (e: Exception) {
      LipsLog.log(this, "error", "lips::update", "failed to start update service", mapOf(
        "error" to (e.message ?: e.toString())))
    }
  }

  fun stopUpdateService() {
    try {
      stopService(Intent(this, LipsUpdateService::class.java))
    } catch (_: Exception) {}
  }

  /** Returns "" on success or a machine-readable reason (see UpdateInstaller). */
  fun installApk(path: String): String = UpdateInstaller.install(this, path)

  fun canInstallApk(): Boolean = UpdateInstaller.canInstall(this)

  // ---------- stay awake (screen on while the app is in front) ----------

  /**
   * Keeps the screen on while Lips is in the foreground (FLAG_KEEP_SCREEN_ON
   * on the activity window). The flag is cleared when disabled or when the
   * activity is destroyed, so it never outlives the app.
   */
  fun setStayAwake(enabled: Boolean): Boolean {
    try {
      if (enabled) {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      } else {
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      }
      LipsLog.log(this, "info", "lips::activity", "stay awake changed", mapOf("enabled" to enabled))
      return enabled
    } catch (e: Exception) {
      LipsLog.log(this, "warn", "lips::activity", "stay awake failed", mapOf("error" to e.toString()))
      return false
    }
  }

  fun isStayAwake(): Boolean {
    return try {
      (window.attributes.flags and WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) != 0
    } catch (_: Exception) {
      false
    }
  }

  fun getGenerationProgress(): String {
    val progress = LipsGenerationService.lastProgress
    return if (!LipsGenerationService.isRunning || progress == null) {
      """{"running":false,"done":0,"total":0,"failed":0,"elapsedMs":0,"etaMs":0,"chapterId":null}"""
    } else {
      """{"running":true,"done":${progress.done},"total":${progress.total},"failed":${progress.failed},"elapsedMs":${progress.elapsedMs},"etaMs":${progress.etaMs},"chapterId":${progress.chapterId.jsonOrNull()}}"""
    }
  }

  // ---------- system settings ----------

  fun openBatterySettings() {
    LipsLog.log(this, "info", "lips::activity", "opening battery settings")
    try {
      val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS)
        .setData(Uri.parse("package:$packageName"))
      startActivity(intent)
    } catch (_: Exception) {
      try {
        startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
      } catch (_: Exception) {
        openAppSettings()
      }
    }
  }

  fun openNotificationSettings() {
    try {
      val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
        .putExtra("android.provider.extra.APP_PACKAGE", packageName)
      startActivity(intent)
    } catch (_: Exception) {
      openAppSettings()
    }
  }

  fun openAppSettings() {
    try {
      val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
        .setData(Uri.parse("package:$packageName"))
      startActivity(intent)
    } catch (_: Exception) {
    }
  }
}

private fun String.jsonOrNull(): String =
  "\"" + replace("\\", "\\\\").replace("\"", "\\\"") + "\""

class NativeBridge(private val activity: MainActivity) {

  @JavascriptInterface
  fun startKeepAlive(text: String) {
    activity.startKeepAlive(text)
  }

  @JavascriptInterface
  fun stopKeepAlive() {
    activity.stopKeepAlive()
  }

  @JavascriptInterface
  fun setGenerationChapter(chapterId: String) {
    if (chapterId.isNotEmpty()) {
      activity.startGenerationService(chapterId)
    } else {
      activity.stopGenerationService()
    }
  }

  @JavascriptInterface
  fun setGenerationSession(chapterId: String, manual: Boolean) {
    if (chapterId.isNotEmpty()) {
      activity.startGenerationService(chapterId, manual)
    } else {
      activity.stopGenerationService()
    }
  }

  @JavascriptInterface
  fun getGenerationProgress(): String = activity.getGenerationProgress()

  @JavascriptInterface
  fun setQueue(json: String, startIndex: Int, autoplay: Boolean) {
    val tracks = NativePlayerManager.parseTracks(json)
    NativePlayerManager.setQueue(tracks, startIndex, autoplay)
    if (autoplay) activity.startKeepAlive("Lips")
  }

  @JavascriptInterface
  fun appendTrack(json: String) {
    val track = NativePlayerManager.parseTrack(json) ?: return
    NativePlayerManager.appendTrack(track)
  }

  @JavascriptInterface
  fun playAt(index: Int) {
    activity.startKeepAlive("Lips")
    NativePlayerManager.playAt(index)
  }

  @JavascriptInterface
  fun playPause() {
    NativePlayerManager.playPause()
  }

  @JavascriptInterface
  fun pause() {
    NativePlayerManager.pause()
  }

  @JavascriptInterface
  fun seekTo(ms: Long) {
    NativePlayerManager.seekTo(ms)
  }

  @JavascriptInterface
  fun setSpeed(rate: Float) {
    NativePlayerManager.setSpeed(rate)
  }

  @JavascriptInterface
  fun getState(): String {
    return NativePlayerManager.getStateJsonBlocking()
  }

  @JavascriptInterface
  fun openBatterySettings() {
    activity.openBatterySettings()
  }

  @JavascriptInterface
  fun openNotificationSettings() {
    activity.openNotificationSettings()
  }

  @JavascriptInterface
  fun openAppSettings() {
    activity.openAppSettings()
  }

  @JavascriptInterface
  fun startUpdateService(text: String) {
    activity.startUpdateService(text)
  }

  @JavascriptInterface
  fun stopUpdateService() {
    activity.stopUpdateService()
  }

  @JavascriptInterface
  fun installApk(path: String): String = activity.installApk(path)

  @JavascriptInterface
  fun canInstallApk(): Boolean = activity.canInstallApk()

  @JavascriptInterface
  fun setStayAwake(enabled: Boolean): Boolean = activity.setStayAwake(enabled)

  @JavascriptInterface
  fun isStayAwake(): Boolean = activity.isStayAwake()

  @JavascriptInterface
  fun log(level: String, target: String, message: String, contextJson: String?) {
    val details = if (contextJson.isNullOrEmpty()) null else try {
      val obj = org.json.JSONObject(contextJson)
      val map = mutableMapOf<String, Any?>()
      val keys = obj.keys()
      while (keys.hasNext()) {
        val k = keys.next()
        map[k] = if (obj.isNull(k)) null else obj.get(k)
      }
      map
    } catch (_: Exception) {
      mapOf("raw" to contextJson)
    }
    try {
      // The Rust logger already stores these in the shared DB; only the DB
      // row is written here to keep one line per event.
      LipsLog.logToDbOnly(activity, level, target, message, details)
    } catch (_: Exception) {
    }
  }
}
