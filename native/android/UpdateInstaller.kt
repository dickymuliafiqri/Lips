package com.lips.audiobook

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File

/**
 * Opens Android's package installer for a downloaded APK.
 *
 * Android never installs silently for a regular app: the user confirms in the
 * system installer. Since Android 8 the app also needs the "install unknown
 * apps" permission, which is granted per app in system settings; when it is
 * missing this opens that settings page and returns "permission-required" so
 * the UI can ask the user to allow it and try again.
 */
object UpdateInstaller {
  const val RESULT_OK = ""
  const val RESULT_PERMISSION_REQUIRED = "permission-required"
  const val RESULT_FILE_NOT_FOUND = "file-not-found"
  const val RESULT_NO_ACTIVITY = "no-installer"

  fun canInstall(context: Context): Boolean {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      context.packageManager.canRequestPackageInstalls()
    } else {
      true
    }
  }

  fun openUnknownSourcesSettings(context: Context) {
    try {
      val intent = Intent(
        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
        Uri.parse("package:${context.packageName}")
      ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      context.startActivity(intent)
    } catch (_: Exception) {
      try {
        context.startActivity(
          Intent(Settings.ACTION_SECURITY_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        )
      } catch (_: Exception) {
      }
    }
  }

  /** Returns "" on success, otherwise a machine-readable reason. */
  fun install(context: Context, apkPath: String): String {
    val file = File(apkPath)
    if (!file.exists() || file.length() == 0L) {
      LipsLog.log(context, "error", "lips::update", "apk file not found", mapOf("path" to apkPath))
      return RESULT_FILE_NOT_FOUND
    }
    if (!canInstall(context)) {
      LipsLog.log(context, "warn", "lips::update", "install permission missing, opening settings")
      openUnknownSourcesSettings(context)
      return RESULT_PERMISSION_REQUIRED
    }
    return try {
      val authority = "${context.packageName}.fileprovider"
      val uri: Uri = FileProvider.getUriForFile(context, authority, file)
      val intent = Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(uri, "application/vnd.android.package-archive")
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      }
      if (intent.resolveActivity(context.packageManager) == null) {
        LipsLog.log(context, "error", "lips::update", "no installer activity available")
        return RESULT_NO_ACTIVITY
      }
      context.startActivity(intent)
      LipsLog.log(context, "notice", "lips::update", "installer opened", mapOf("apk" to file.name))
      RESULT_OK
    } catch (e: Exception) {
      LipsLog.log(context, "error", "lips::update", "failed to open installer", mapOf(
        "error" to (e.message ?: e.toString())))
      "install-failed: ${e.message ?: e.toString()}"
    }
  }
}
