package com.ninelfx.hoshi

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat

/** The texts come from Rust (background_downloads/notification.rs), already translated. */
object DownloadNotification {
  const val PAUSE = "com.ninelfx.hoshi.downloads.PAUSE"
  const val CANCEL_ALL = "com.ninelfx.hoshi.downloads.CANCEL_ALL"
  const val DISMISSED = "com.ninelfx.hoshi.downloads.DISMISSED"

  const val PROGRESS_ID = 1
  private const val RESULT_ID = 2
  private const val CHANNEL_ID = "downloads"

  private var channelName: String? = null

  fun progress(context: Context, labels: DownloadLabels, content: DownloadContent): Notification {
    val builder = base(context, labels, content)
      .setSmallIcon(android.R.drawable.stat_sys_download)
      .setSubText(content.subText)
      .setOngoing(true)
      .setDeleteIntent(action(context, DISMISSED))
    content.percent?.let { builder.setProgress(100, it.coerceAtLeast(0), it < 0) }
    if (content.canStop) {
      builder.addAction(0, labels.pause, action(context, PAUSE))
      builder.addAction(0, labels.cancelAll, action(context, CANCEL_ALL))
    }
    return builder.build()
  }

  fun showResult(context: Context, labels: DownloadLabels, content: DownloadContent) {
    val notification = base(context, labels, content)
      .setSmallIcon(android.R.drawable.stat_sys_download_done)
      .setAutoCancel(true)
      .build()
    post(context, RESULT_ID, notification)
  }

  fun clearResult(context: Context) = NotificationManagerCompat.from(context).cancel(RESULT_ID)

  @SuppressLint("MissingPermission") // without it, Android drops the notification and nothing else
  fun post(context: Context, id: Int, notification: Notification) =
    NotificationManagerCompat.from(context).notify(id, notification)

  private fun base(context: Context, labels: DownloadLabels, content: DownloadContent): NotificationCompat.Builder {
    createChannel(context, labels.channel)
    val open = PendingIntent.getActivity(
      context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
    )
    return NotificationCompat.Builder(context, CHANNEL_ID)
      .setContentTitle(content.title)
      .setContentText(content.text.lineSequence().first())
      .setStyle(NotificationCompat.BigTextStyle().bigText(content.text))
      .setContentIntent(open)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setOnlyAlertOnce(true)
  }

  private fun createChannel(context: Context, name: String) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || name == channelName) return
    val channel = NotificationChannel(CHANNEL_ID, name, NotificationManager.IMPORTANCE_LOW)
    channel.setShowBadge(false)
    context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    channelName = name
  }

  private fun action(context: Context, action: String): PendingIntent = PendingIntent.getBroadcast(
    context, 0, Intent(action).setPackage(context.packageName), PendingIntent.FLAG_IMMUTABLE
  )
}
