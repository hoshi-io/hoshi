package com.ninelfx.hoshi

import android.annotation.SuppressLint
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.ServiceCompat

private const val TAG = "DownloadService"

/**
 * Does nothing itself: while it runs, Android lets the app keep working in the background, and
 * the downloads happen in Rust as usual.
 */
class DownloadService : Service() {

  private lateinit var wakeLock: PowerManager.WakeLock
  private var foreground = false
  /** Since Android 14 it can be swiped away. The next update would bring it back. */
  private var dismissed = false

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    val power = getSystemService(Context.POWER_SERVICE) as PowerManager
    wakeLock = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "hoshi:downloads")
    wakeLock.setReferenceCounted(false)
    running = this
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
    try {
      ServiceCompat.startForeground(this, DownloadNotification.PROGRESS_ID, notification(), type)
      foreground = true
      applyWakeLock()
    } catch (e: IllegalStateException) {
      // Left the app in the meantime, or used up the daily limit.
      Log.w(TAG, "not allowed to run in the foreground: ${e.message}")
      stopSelf()
    }
    return START_NOT_STICKY
  }

  // Android 15+ gives this type of service about 6 h a day, and crashes the app if it goes on.
  override fun onTimeout(startId: Int, fgsType: Int) {
    Log.i(TAG, "daily limit reached")
    stopSelf()
  }

  override fun onDestroy() {
    if (running === this) running = null
    wakeLock.release()
    super.onDestroy()
  }

  private fun refresh() {
    if (!foreground) return
    applyWakeLock()
    if (!dismissed) DownloadNotification.post(this, DownloadNotification.PROGRESS_ID, notification())
  }

  @SuppressLint("WakelockTimeout") // released when the queue stops downloading, or with the service
  private fun applyWakeLock() {
    if (wanted.awake) wakeLock.acquire() else wakeLock.release()
  }

  private fun notification() =
    DownloadNotification.progress(this, wanted.labels, wanted.content ?: DownloadContent())

  // Everything here runs on the main thread.
  companion object {
    private var running: DownloadService? = null
    private var wanted = KeepAliveArgs()

    fun update(context: Context, args: KeepAliveArgs) {
      wanted = args
      val intent = Intent(context, DownloadService::class.java)
      if (!args.on) {
        running = null // it takes a moment to stop, and a new download may need another one
        context.stopService(intent)
        return
      }
      running?.let {
        it.refresh()
        return
      }
      try {
        // Not startForegroundService: that one crashes the app if the queue ends right away.
        context.startService(intent)
      } catch (e: IllegalStateException) {
        Log.w(TAG, "can't start from the background: ${e.message}")
      }
    }

    fun dismissed() {
      running?.dismissed = true
    }
  }
}
