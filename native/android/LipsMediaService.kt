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
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.MediaPlayer
import android.media.PlaybackParams
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

data class NativeTrack(
  val id: String,
  val chapterId: String,
  val idx: Int,
  val path: String,
  val title: String,
)

/**
 * Owns the MediaPlayer queue. All mutations are posted to the main handler,
 * so playback keeps advancing in native code even while the WebView is
 * paused in the background. The service keeps the process foreground.
 */
object NativePlayerManager {
  val handler = Handler(Looper.getMainLooper())

  @Volatile var appContext: Context? = null
  @Volatile var service: LipsMediaService? = null

  var queue = mutableListOf<NativeTrack>()
  var index: Int = -1
  var playing: Boolean = false
  var prepared: Boolean = false
  var endedWaiting: Boolean = false
  var speed: Float = 1f
  var statusText: String = "Lips"
  var generationChapterId: String? = null

  @Volatile var snapPositionMs: Long = 0
  @Volatile var snapDurationMs: Long = 0
  @Volatile var snapIsPlaying: Boolean = false

  var pendingSeekMs: Long? = null
  var wakeLock: PowerManager.WakeLock? = null
  var generationWakeHeld: Boolean = false
  var audioFocusRequest: AudioFocusRequest? = null
  var resumeAfterFocusLoss: Boolean = false

  val mediaPlayer: MediaPlayer by lazy { MediaPlayer() }

  private val pollRunnable = object : Runnable {
    override fun run() {
      try {
        pollDb()
      } catch (_: Exception) {
      }
      handler.postDelayed(this, 3000)
    }
  }

  fun bind(ctx: Context, svc: LipsMediaService) {
    appContext = ctx.applicationContext
    service = svc
    if (wakeLock == null) {
      val pm = ctx.getSystemService(Context.POWER_SERVICE) as PowerManager
      wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Lips::Generation")
    }
    mediaPlayer.setOnPreparedListener {
      prepared = true
      snapDurationMs = try { it.duration.toLong() } catch (_: Exception) { 0 }
      applySpeedLocked()
      pendingSeekMs?.let { pos ->
        try { it.seekTo(pos.toInt()) } catch (_: Exception) {}
        snapPositionMs = pos
        pendingSeekMs = null
      }
      if (shouldAutoplay) {
        startPlaybackLocked()
      }
      updateMediaState()
      service?.refreshNotification()
    }
    mediaPlayer.setOnCompletionListener {
      onTrackCompletedLocked()
    }
    mediaPlayer.setOnErrorListener { _, _, _ ->
      onTrackCompletedLocked()
      true
    }
    handler.removeCallbacks(pollRunnable)
    handler.postDelayed(pollRunnable, 3000)
  }

  fun unbind() {
    handler.removeCallbacks(pollRunnable)
    releaseGenerationWakeLocked()
    try { mediaPlayer.stop() } catch (_: Exception) {}
    mediaPlayer.reset()
    prepared = false
    playing = false
    snapIsPlaying = false
    service = null
  }

  var shouldAutoplay: Boolean = false

  fun post(block: () -> Unit) {
    handler.post(block)
  }

  // ---------- queue / transport (main thread via post) ----------

  fun setQueue(tracks: List<NativeTrack>, startIndex: Int, autoplay: Boolean) {
    post {
      queue.clear()
      queue.addAll(tracks)
      index = if (tracks.isEmpty()) -1 else startIndex.coerceIn(0, tracks.lastIndex)
      endedWaiting = false
      shouldAutoplay = autoplay
      if (tracks.isEmpty()) {
        stopPlaybackLocked()
      } else {
        loadTrackLocked(index, autoplay)
      }
      service?.ensureForeground()
      updateMediaState()
      service?.refreshNotification()
    }
  }

  fun appendTrack(track: NativeTrack) {
    post { appendTrackLocked(track) }
  }

  fun appendTrackLocked(track: NativeTrack) {
    if (queue.any { it.id == track.id }) return
    val insertAt = queue.indexOfFirst { it.idx > track.idx }.let { if (it < 0) queue.size else it }
    queue.add(insertAt, track)
    if (insertAt <= index && index >= 0) index += 1
    if (endedWaiting) {
      val current = queue.getOrNull(index)
      if (current != null && track.chapterId == current.chapterId && insertAt > index) {
        endedWaiting = false
        loadTrackLocked(insertAt, true)
      }
    }
    service?.refreshNotification()
  }

  fun playAt(idx: Int) {
    post {
      if (queue.isEmpty()) return@post
      val target = idx.coerceIn(0, queue.lastIndex)
      if (target == index && prepared) {
        // Same track: resume; if it had ended, replay from the start.
        if (endedWaiting) {
          endedWaiting = false
          try { mediaPlayer.seekTo(0) } catch (_: Exception) {}
        }
        startPlaybackLocked()
      } else {
        index = target
        endedWaiting = false
        loadTrackLocked(target, true)
      }
      service?.ensureForeground()
      updateMediaState()
      service?.refreshNotification()
    }
  }

  fun playPause() {
    post {
      if (playing) pauseLocked() else playLocked()
    }
  }

  fun play() {
    post { playLocked() }
  }

  fun pause() {
    post { pauseLocked() }
  }

  fun playLocked() {
    if (queue.isEmpty()) return
    if (!prepared) {
      shouldAutoplay = true
      loadTrackLocked(index.coerceAtLeast(0), true)
    } else {
      startPlaybackLocked()
    }
    service?.ensureForeground()
    updateMediaState()
    service?.refreshNotification()
  }

  fun pauseLocked() {
    if (prepared) {
      try { mediaPlayer.pause() } catch (_: Exception) {}
    }
    playing = false
    snapIsPlaying = false
    snapPositionMs = currentPositionLocked()
    updateMediaState()
    service?.refreshNotification()
  }

  fun next() {
    post {
      if (index + 1 < queue.size) {
        index += 1
        loadTrackLocked(index, true)
      }
      service?.ensureForeground()
      updateMediaState()
      service?.refreshNotification()
    }
  }

  fun prev() {
    post {
      if (index > 0) {
        index -= 1
        loadTrackLocked(index, true)
      } else if (prepared) {
        try { mediaPlayer.seekTo(0) } catch (_: Exception) {}
        snapPositionMs = 0
        startPlaybackLocked()
      }
      service?.ensureForeground()
      updateMediaState()
      service?.refreshNotification()
    }
  }

  fun seekTo(ms: Long) {
    post {
      pendingSeekMs = ms
      if (prepared) {
        try { mediaPlayer.seekTo(ms.toInt()) } catch (_: Exception) {}
        snapPositionMs = ms
        pendingSeekMs = null
      }
      updateMediaState()
    }
  }

  fun setSpeed(rate: Float) {
    post {
      speed = rate.coerceIn(0.5f, 2.5f)
      if (prepared) applySpeedLocked()
      updateMediaState()
    }
  }

  fun setGenerationChapter(id: String?) {
    post {
      generationChapterId = id?.takeIf { it.isNotEmpty() }
      if (generationChapterId != null) {
        acquireGenerationWakeLocked()
        service?.ensureForeground()
      }
    }
  }

  fun setStatusText(text: String) {
    post {
      statusText = text
      service?.refreshNotification()
    }
  }

  // ---------- internals (main thread) ----------

  fun currentTrack(): NativeTrack? = queue.getOrNull(index)

  fun currentPositionLocked(): Long {
    return if (prepared) {
      try { mediaPlayer.currentPosition.toLong() } catch (_: Exception) { snapPositionMs }
    } else snapPositionMs
  }

  fun applySpeedLocked() {
    try {
      mediaPlayer.playbackParams = PlaybackParams().setSpeed(speed)
    } catch (_: Exception) {}
  }

  fun loadTrackLocked(idx: Int, autoplay: Boolean) {
    val track = queue.getOrNull(idx) ?: return
    index = idx
    shouldAutoplay = autoplay
    prepared = false
    playing = false
    snapIsPlaying = false
    snapPositionMs = pendingSeekMs ?: 0
    snapDurationMs = track.durationMsFallback()
    try {
      mediaPlayer.reset()
      appContext?.let { ctx -> mediaPlayer.setWakeMode(ctx, PowerManager.PARTIAL_WAKE_LOCK) }
      mediaPlayer.setAudioAttributes(
        AudioAttributes.Builder()
          .setUsage(AudioAttributes.USAGE_MEDIA)
          .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
          .build()
      )
      mediaPlayer.setDataSource(track.path)
      mediaPlayer.prepareAsync()
    } catch (_: Exception) {
      onTrackCompletedLocked()
    }
    try { service?.session } catch (_: Exception) { null }?.let { session ->
      try {
        session.setMetadata(
          MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, track.title)
            .putString(MediaMetadata.METADATA_KEY_ALBUM, "Lips")
            .putLong(MediaMetadata.METADATA_KEY_DURATION, snapDurationMs)
            .build()
        )
      } catch (_: Exception) {}
    }
    updateMediaState()
    service?.refreshNotification()
  }

  fun startPlaybackLocked() {
    requestAudioFocusLocked()
    try {
      applySpeedLocked()
      mediaPlayer.start()
      playing = true
      snapIsPlaying = true
    } catch (_: Exception) {}
    updateMediaState()
    service?.refreshNotification()
  }

  fun stopPlaybackLocked() {
    try { mediaPlayer.stop() } catch (_: Exception) {}
    try { mediaPlayer.reset() } catch (_: Exception) {}
    prepared = false
    playing = false
    snapIsPlaying = false
    snapPositionMs = 0
    index = -1
    updateMediaState()
  }

  fun onTrackCompletedLocked() {
    playing = false
    snapIsPlaying = false
    prepared = false
    if (index + 1 < queue.size) {
      index += 1
      loadTrackLocked(index, true)
    } else {
      endedWaiting = true
      snapPositionMs = snapDurationMs
      updateMediaState()
      service?.refreshNotification()
      checkIdleStop()
    }
  }

  fun updateMediaState() {
    val session = try { service?.session } catch (_: Exception) { null } ?: return
    val state = when {
      playing -> PlaybackState.STATE_PLAYING
      prepared -> PlaybackState.STATE_PAUSED
      endedWaiting -> PlaybackState.STATE_STOPPED
      else -> PlaybackState.STATE_PAUSED
    }
    val position = currentPositionLocked()
    snapPositionMs = position
    try {
      session.setPlaybackState(
        PlaybackState.Builder()
          .setActions(
            PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
              PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or
              PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_SEEK_TO
          )
          .setState(state, position, speed.toDouble())
          .build()
      )
    } catch (_: Exception) {}
  }

  fun requestAudioFocusLocked() {
    val ctx = appContext ?: return
    val am = ctx.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    if (audioFocusRequest == null) {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        audioFocusRequest = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
          .setAudioAttributes(
            AudioAttributes.Builder()
              .setUsage(AudioAttributes.USAGE_MEDIA)
              .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
              .build()
          )
          .setOnAudioFocusChangeListener { change ->
            post {
              when (change) {
                AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                  resumeAfterFocusLoss = playing
                  if (playing) pauseLocked()
                }
                AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                  try { mediaPlayer.setVolume(0.2f, 0.2f) } catch (_: Exception) {}
                }
                AudioManager.AUDIOFOCUS_GAIN -> {
                  try { mediaPlayer.setVolume(1f, 1f) } catch (_: Exception) {}
                  if (resumeAfterFocusLoss) {
                    resumeAfterFocusLoss = false
                    startPlaybackLocked()
                  }
                }
                AudioManager.AUDIOFOCUS_LOSS -> {
                  resumeAfterFocusLoss = false
                  if (playing) pauseLocked()
                }
              }
            }
          }
          .build()
      }
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      audioFocusRequest?.let { am.requestAudioFocus(it) }
    }
  }

  fun acquireGenerationWakeLocked() {
    val wl = wakeLock ?: return
    try {
      if (!wl.isHeld || !generationWakeHeld) {
        wl.acquire(10 * 60 * 1000L)
        generationWakeHeld = true
      }
    } catch (_: Exception) {}
  }

  fun releaseGenerationWakeLocked() {
    try {
      if (wakeLock?.isHeld == true) wakeLock?.release()
    } catch (_: Exception) {}
    generationWakeHeld = false
  }

  // ---------- state snapshot for JS ----------

  fun getStateJson(): String {
    // Fast path from snapshots (binder thread safe enough), refreshed by poll.
    val track = currentTrack()
    val obj = JSONObject()
    obj.put("trackId", track?.id ?: JSONObject.NULL)
    obj.put("chapterId", track?.chapterId ?: JSONObject.NULL)
    obj.put("idx", track?.idx ?: -1)
    obj.put("index", index)
    obj.put("isPlaying", playing && snapIsPlaying)
    obj.put("positionMs", snapPositionMs)
    obj.put("durationMs", snapDurationMs)
    obj.put("speed", speed.toDouble())
    obj.put("queueSize", queue.size)
    return obj.toString()
  }

  fun getStateJsonBlocking(): String {
    val latch = CountDownLatch(1)
    var result = getStateJson()
    handler.post {
      try {
        if (prepared) {
          snapPositionMs = mediaPlayer.currentPosition.toLong()
          snapDurationMs = mediaPlayer.duration.toLong()
        }
        snapIsPlaying = playing
      } catch (_: Exception) {}
      result = getStateJson()
      latch.countDown()
    }
    try {
      latch.await(150, TimeUnit.MILLISECONDS)
    } catch (_: Exception) {}
    return result
  }

  // ---------- DB polling (append generated + spot + idle stop) ----------

  fun candidateDirs(): List<File> {
    val ctx = appContext ?: service ?: return emptyList()
    val dirs = mutableListOf<File>()
    try { dirs.add(ctx.filesDir) } catch (_: Exception) {}
    try { dirs.add(ctx.cacheDir) } catch (_: Exception) {}
    try { ctx.getExternalFilesDir(null)?.let { dirs.add(it) } } catch (_: Exception) {}
    try { dirs.add(File(ctx.getDatabasePath("lips.db").parentFile?.absolutePath ?: "")) } catch (_: Exception) {}
    return dirs.filter { it.absolutePath.isNotEmpty() }.distinct()
  }

  fun resolveAudioFile(rel: String): File? {
    if (rel.startsWith("/")) {
      val f = File(rel)
      return if (f.exists()) f else null
    }
    for (base in candidateDirs()) {
      val f = File(base, rel)
      if (f.exists()) return f
    }
    return null
  }

  @Volatile var cachedDbPath: String? = null

  fun searchDbFile(dir: File, depth: Int): File? {
    if (depth > 3) return null
    val children = try { dir.listFiles() } catch (_: Exception) { null } ?: return null
    for (child in children) {
      if (child.isFile && child.name == "lips.db") return child
      if (child.isDirectory && child.name !in setOf("audio", "engines") && depth < 3) {
        searchDbFile(child, depth + 1)?.let { return it }
      }
    }
    return null
  }

  fun findDbFile(): File? {
    cachedDbPath?.let {
      val f = File(it)
      if (f.exists()) return f
    }
    val candidates = mutableListOf<File>()
    try { candidates.add(File(appContext?.filesDir ?: File(""), "lips.db")) } catch (_: Exception) {}
    try { appContext?.getDatabasePath("lips.db")?.let { candidates.add(it) } } catch (_: Exception) {}
    try { appContext?.getExternalFilesDir(null)?.let { candidates.add(File(it, "lips.db")) } } catch (_: Exception) {}
    for (file in candidates) {
      if (file.exists()) {
        cachedDbPath = file.absolutePath
        return file
      }
    }
    // Fallback: shallow search under filesDir (Tauri's config dir may nest).
    try {
      appContext?.filesDir?.let { root ->
        searchDbFile(root, 0)?.let {
          cachedDbPath = it.absolutePath
          return it
        }
      }
    } catch (_: Exception) {}
    return null
  }

  fun openDb(): SQLiteDatabase? {
    val file = findDbFile() ?: return null
    return try {
      SQLiteDatabase.openDatabase(file.absolutePath, null, SQLiteDatabase.OPEN_READWRITE)
    } catch (_: Exception) {
      cachedDbPath = null
      null
    }
  }

  fun pollDb() {
    if (prepared) {
      try {
        snapPositionMs = mediaPlayer.currentPosition.toLong()
        snapDurationMs = mediaPlayer.duration.toLong()
      } catch (_: Exception) {}
    }
    snapIsPlaying = playing

    val db = openDb() ?: return
    try {
      val genChapter = generationChapterId
      if (genChapter != null) {
        appendGeneratedFromDb(db, genChapter)
        // The frontend clears generationChapterId when the job ends; while it
        // is set we hold the wake lock (covers single-paragraph synth too,
        // which has no jobs row).
        acquireGenerationWakeLocked()
        if (!isGenerationRunning(db, genChapter) && statusText.startsWith("Generating")) {
          statusText = "Lips"
          service?.refreshNotification()
        }
      } else {
        releaseGenerationWakeLocked()
      }
      writeSpot(db)
      checkIdleStop(db)
    } catch (_: Exception) {
    } finally {
      try { db.close() } catch (_: Exception) {}
    }
  }

  fun appendGeneratedFromDb(db: SQLiteDatabase, chapterId: String) {
    val known = queue.map { it.id }.toSet()
    var maxIdx = queue.filter { it.chapterId == chapterId }.maxOfOrNull { it.idx } ?: -1
    db.rawQuery(
      "SELECT id, idx, text, audio_path FROM segments WHERE chapter_id = ? AND status = 'done' AND audio_path IS NOT NULL ORDER BY idx ASC",
      arrayOf(chapterId)
    ).use { cursor ->
      while (cursor.moveToNext()) {
        val id = cursor.getString(0) ?: continue
        val idx = cursor.getInt(1)
        if (id in known || idx <= maxIdx) continue
        val rel = cursor.getString(3) ?: continue
        val file = resolveAudioFile(rel) ?: continue
        val text = cursor.getString(2) ?: ""
        val track = NativeTrack(id, chapterId, idx, file.absolutePath, text.take(80))
        appendTrackLocked(track)
        maxIdx = idx
      }
    }
  }

  fun isGenerationRunning(db: SQLiteDatabase, chapterId: String): Boolean {
    db.rawQuery(
      "SELECT status FROM jobs WHERE chapter_id = ? ORDER BY started_at DESC LIMIT 1",
      arrayOf(chapterId)
    ).use { cursor ->
      return if (cursor.moveToFirst()) cursor.getString(0) == "running" else false
    }
  }

  fun writeSpot(db: SQLiteDatabase) {
    val track = currentTrack() ?: return
    val now = System.currentTimeMillis()
    try {
      db.execSQL(
        "INSERT INTO chapter_spots (chapter_id, segment_id, idx, position_ms, speed, updated_at) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(chapter_id) DO UPDATE SET segment_id = excluded.segment_id, idx = excluded.idx, position_ms = excluded.position_ms, speed = excluded.speed, updated_at = excluded.updated_at",
        arrayOf<Any>(track.chapterId, track.id, track.idx.toLong(), snapPositionMs, speed.toDouble(), now)
      )
    } catch (_: Exception) {}
    try {
      db.execSQL(
        "INSERT INTO playback_state (id, chapter_id, segment_id, position_ms, speed, updated_at) VALUES (1, ?, ?, ?, ?, ?) ON CONFLICT(id) DO UPDATE SET chapter_id = excluded.chapter_id, segment_id = excluded.segment_id, position_ms = excluded.position_ms, speed = excluded.speed, updated_at = excluded.updated_at",
        arrayOf<Any>(track.chapterId, track.id, snapPositionMs, speed.toDouble(), now)
      )
    } catch (_: Exception) {}
  }

  fun checkIdleStop(db: SQLiteDatabase? = null) {
    if (playing) return
    // Download/export keep-alive sessions use a non-playback status text;
    // the frontend stops the service explicitly when they finish. Never
    // self-stop underneath them just because the playback queue is empty.
    if (statusText != "Lips") return
    // Generation in progress (chapter id is cleared by the frontend at the
    // end of the job): stay foreground no matter what the queue holds.
    if (generationChapterId != null) return
    val exhausted = endedWaiting || queue.isEmpty()
    if (exhausted) {
      service?.stopSelf()
    }
  }

  fun parseTracks(json: String): List<NativeTrack> {
    val out = mutableListOf<NativeTrack>()
    try {
      val arr = JSONArray(json)
      for (i in 0 until arr.length()) {
        val o = arr.getJSONObject(i)
        val path = o.optString("audioFile", o.optString("path", ""))
        if (path.isEmpty()) continue
        out.add(
          NativeTrack(
            id = o.optString("segmentId", o.optString("id", "")),
            chapterId = o.optString("chapterId", ""),
            idx = o.optInt("idx", i),
            path = path,
            title = o.optString("text", o.optString("title", "")),
          )
        )
      }
    } catch (_: Exception) {}
    return out
  }

  fun parseTrack(json: String): NativeTrack? = parseTracks("[$json]").firstOrNull()
}

fun NativeTrack.durationMsFallback(): Long {
  // Duration refined onPrepared; placeholder until then.
  return 0L
}

/**
 * Foreground service keeping the process alive for generation and playback.
 * Declared in the plugin/app manifest with foregroundServiceType mediaPlayback.
 */
class LipsMediaService : Service() {
  companion object {
    const val ACTION_START = "com.lips.audiobook.START"
    const val ACTION_STOP = "com.lips.audiobook.STOP"
    const val ACTION_PLAY_PAUSE = "com.lips.audiobook.PLAY_PAUSE"
    const val ACTION_NEXT = "com.lips.audiobook.NEXT"
    const val ACTION_PREV = "com.lips.audiobook.PREV"
    const val CHANNEL_ID = "lips_playback"
    const val NOTIFICATION_ID = 42

    fun startIntent(ctx: Context, text: String): Intent =
      Intent(ctx, LipsMediaService::class.java)
        .setAction(ACTION_START)
        .putExtra("text", text)
  }

  lateinit var session: MediaSession
  private var foregroundStarted = false

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    NativePlayerManager.bind(this, this)
    session = MediaSession(this, "Lips").apply {
      setCallback(object : MediaSession.Callback() {
        override fun onPlay() { NativePlayerManager.play() }
        override fun onPause() { NativePlayerManager.pause() }
        override fun onSkipToNext() { NativePlayerManager.next() }
        override fun onSkipToPrevious() { NativePlayerManager.prev() }
        override fun onSeekTo(pos: Long) { NativePlayerManager.seekTo(pos) }
      }, Handler(Looper.getMainLooper()))
      isActive = true
    }
    createChannel()
    startForegroundCompat(buildNotification())
    foregroundStarted = true
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    intent?.action?.let { action ->
      when (action) {
        ACTION_STOP -> {
          stopForegroundCompat()
          stopSelf()
          return START_NOT_STICKY
        }
        ACTION_PLAY_PAUSE -> NativePlayerManager.playPause()
        ACTION_NEXT -> NativePlayerManager.next()
        ACTION_PREV -> NativePlayerManager.prev()
        ACTION_START -> {
          intent.getStringExtra("text")?.let { NativePlayerManager.setStatusText(it) }
          ensureForeground()
        }
      }
    }
    return START_STICKY
  }

  override fun onDestroy() {
    NativePlayerManager.unbind()
    try { session.release() } catch (_: Exception) {}
    super.onDestroy()
  }

  fun createChannel() {
    val manager = getSystemService(NotificationManager::class.java)
    if (manager.getNotificationChannel(CHANNEL_ID) == null) {
      manager.createNotificationChannel(
        Notification.NotificationChannel(CHANNEL_ID, "Playback", NotificationManager.IMPORTANCE_LOW)
      )
    }
  }

  fun ensureForeground() {
    if (foregroundStarted) {
      refreshNotification()
      return
    }
    startForegroundCompat(buildNotification())
    foregroundStarted = true
  }

  fun refreshNotification() {
    try {
      getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, buildNotification())
    } catch (_: Exception) {}
  }

  fun startForegroundCompat(notification: Notification) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
    } else {
      startForeground(NOTIFICATION_ID, notification)
    }
  }

  fun stopForegroundCompat() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
      stopForeground(STOP_FOREGROUND_REMOVE)
    } else {
      @Suppress("DEPRECATION")
      stopForeground(true)
    }
    foregroundStarted = false
  }

  fun buildNotification(): Notification {
    val track = NativePlayerManager.currentTrack()
    val title = NativePlayerManager.statusText
    val text = track?.title?.takeIf { it.isNotBlank() } ?: "Lips"

    fun actionIntent(action: String, requestCode: Int): PendingIntent {
      val intent = Intent(this, LipsMediaService::class.java).setAction(action)
      return PendingIntent.getService(
        this, requestCode, intent,
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
      )
    }

    val playPauseIcon = if (NativePlayerManager.playing) {
      android.R.drawable.ic_media_pause
    } else {
      android.R.drawable.ic_media_play
    }

    return Notification.Builder(this, CHANNEL_ID)
      .setSmallIcon(android.R.drawable.ic_media_play)
      .setContentTitle(title)
      .setContentText(text)
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setStyle(
        Notification.MediaStyle()
          .setMediaSession(session.sessionToken)
          .setShowActionsInCompactView(0, 1, 2)
      )
      .addAction(Notification.Action.Builder(android.R.drawable.ic_media_previous, "Previous", actionIntent(ACTION_PREV, 1)).build())
      .addAction(Notification.Action.Builder(playPauseIcon, if (NativePlayerManager.playing) "Pause" else "Play", actionIntent(ACTION_PLAY_PAUSE, 2)).build())
      .addAction(Notification.Action.Builder(android.R.drawable.ic_media_next, "Next", actionIntent(ACTION_NEXT, 3)).build())
      .build()
  }
}
