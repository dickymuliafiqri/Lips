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
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  private var bridgeInstalled = false
  private val mainHandler = Handler(Looper.getMainLooper())

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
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
      return
    }
    if (attempt < 33) {
      mainHandler.postDelayed({ tryInstallBridge(attempt + 1) }, 300)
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

  fun startKeepAlive(text: String) {
    val intent = LipsMediaService.startIntent(this, text)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      startForegroundService(intent)
    } else {
      startService(intent)
    }
    NativePlayerManager.setStatusText(text)
  }

  fun stopKeepAlive() {
    stopService(Intent(this, LipsMediaService::class.java))
  }

  fun openBatterySettings() {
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
    NativePlayerManager.setGenerationChapter(chapterId)
    if (chapterId.isNotEmpty()) {
      activity.startKeepAlive("Generating audiobook…")
    }
  }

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
}
