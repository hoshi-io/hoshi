package com.ninelfx.hoshi

import android.Manifest
import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

private const val ASKED = "asked_notifications"

@InvokeArg
class WatchArgs {
  lateinit var channel: Channel
}

@InvokeArg
class KeepAliveArgs {
  var on: Boolean = false
  var awake: Boolean = false
  var labels: DownloadLabels = DownloadLabels()
  var content: DownloadContent? = null
}

@InvokeArg
class DownloadLabels {
  var channel: String = ""
  var pause: String = ""
  var cancelAll: String = ""
}

@InvokeArg
class DownloadContent {
  var title: String = ""
  var text: String = ""
  var subText: String? = null
  var percent: Int? = null
  var canStop: Boolean = false
}

/** The other half is background_downloads/mod.rs. */
@TauriPlugin
class DownloadsPlugin(private val activity: Activity) : Plugin(activity) {

  private var channel: Channel? = null
  private var onCellular = false
  private var inBackground = false
  private var wanted = KeepAliveArgs()

  private val networkCallback = object : ConnectivityManager.NetworkCallback() {
    override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
      val cellular = isCellular(capabilities)
      activity.runOnUiThread {
        if (cellular != onCellular) {
          onCellular = cellular
          report()
        }
      }
    }
  }

  private val buttons = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      when (intent.action) {
        DownloadNotification.PAUSE -> send("pause")
        DownloadNotification.CANCEL_ALL -> send("cancelAll")
        DownloadNotification.DISMISSED -> DownloadService.dismissed()
      }
    }
  }

  @Command
  fun watch(invoke: Invoke) {
    channel = invoke.parseArgs(WatchArgs::class.java).channel
    val connectivity = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    onCellular = isCellular(connectivity.getNetworkCapabilities(connectivity.activeNetwork))
    report()
    connectivity.registerDefaultNetworkCallback(networkCallback)
    val actions = IntentFilter().apply {
      addAction(DownloadNotification.PAUSE)
      addAction(DownloadNotification.CANCEL_ALL)
      addAction(DownloadNotification.DISMISSED)
    }
    ContextCompat.registerReceiver(activity, buttons, actions, ContextCompat.RECEIVER_NOT_EXPORTED)
    invoke.resolve()
  }

  @Command
  fun keepAlive(invoke: Invoke) {
    val args = invoke.parseArgs(KeepAliveArgs::class.java)
    activity.runOnUiThread {
      wanted = args
      if (args.on) askForNotifications()
      DownloadService.update(activity, args)
      val content = args.content
      // While the app is on screen, it already shows how it went.
      if (!args.on && inBackground && content != null) DownloadNotification.showResult(activity, args.labels, content)
      invoke.resolve()
    }
  }

  override fun onStop() {
    inBackground = true
    report()
  }

  override fun onResume() {
    DownloadNotification.clearResult(activity)
    if (inBackground) {
      inBackground = false
      report()
    }
    // Android may have stopped it, or refused to start it, while the app wasn't visible. Also
    // after answering the permission question: the notification only shows if posted again.
    DownloadService.update(activity, wanted)
  }

  override fun onDestroy() {
    val connectivity = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    try {
      connectivity.unregisterNetworkCallback(networkCallback)
      activity.unregisterReceiver(buttons)
    } catch (_: IllegalArgumentException) {
      // never registered
    }
  }

  /** Once, with the first download. Without it everything works the same, only unseen. */
  private fun askForNotifications() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU || inBackground) return
    val permission = Manifest.permission.POST_NOTIFICATIONS
    if (ContextCompat.checkSelfPermission(activity, permission) == PackageManager.PERMISSION_GRANTED) return
    val prefs = activity.getSharedPreferences("downloads", Context.MODE_PRIVATE)
    if (prefs.getBoolean(ASKED, false)) return
    prefs.edit().putBoolean(ASKED, true).apply()
    ActivityCompat.requestPermissions(activity, arrayOf(permission), 1)
  }

  private fun report() {
    send("state") {
      put("onCellular", onCellular)
      put("inBackground", inBackground)
    }
  }

  private fun send(type: String, fill: JSObject.() -> Unit = {}) {
    channel?.send(JSObject().apply {
      put("type", type)
      fill()
    })
  }

  private fun isCellular(capabilities: NetworkCapabilities?) =
    capabilities?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true
}
