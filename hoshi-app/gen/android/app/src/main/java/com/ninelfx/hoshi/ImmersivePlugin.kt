package com.ninelfx.hoshi

import android.os.Build
import android.util.Log
import android.view.WindowInsets
import android.view.WindowInsetsController
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import app.tauri.plugin.Invoke
import android.view.WindowManager
import android.webkit.WebView
import android.media.AudioManager
import android.graphics.Color
import androidx.core.view.WindowCompat

private const val TAG = "ImmersivePlugin"

@InvokeArg
class LevelArgs {
  var level: Float = 0.5f
}

@InvokeArg
class ThemeArgs {
  var theme: String = "dark"
}

@TauriPlugin
class ImmersivePlugin(private val activity: android.app.Activity) : Plugin(activity) {

  private val audioManager: AudioManager by lazy {
    activity.getSystemService(android.content.Context.AUDIO_SERVICE) as AudioManager
  }

  private var originalLayoutParams: WindowManager.LayoutParams? = null
  private var originalSystemUiVisibility: Int? = null
  private var originalStatusBarColor: Int? = null
  private var originalNavigationBarColor: Int? = null


  @Suppress("DEPRECATION")
  private val immersiveFlags = (
    android.view.View.SYSTEM_UI_FLAG_FULLSCREEN
      or android.view.View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
      or android.view.View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
      or android.view.View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
      or android.view.View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
    )

  private var isImmersive = false
  private var webView: WebView? = null

  override fun load(webView: WebView) {
    super.load(webView)
    this.webView = webView
  }

  @Command
  fun setTheme(invoke: Invoke) {
    val args = invoke.parseArgs(ThemeArgs::class.java)
    activity.runOnUiThread {
      AppTheme.save(activity, args.theme)
      if (!isImmersive) AppTheme.styleBars(activity)
      // The page paints its own background by now; the video needs to show through.
      webView?.setBackgroundColor(Color.TRANSPARENT)
      invoke.resolve(JSObject())
    }
  }

  @Command
  fun enter(invoke: Invoke) {
    activity.runOnUiThread {
      try {
        if (originalLayoutParams == null) {
          originalLayoutParams = WindowManager.LayoutParams().apply {
            copyFrom(activity.window.attributes)
          }
        }
        if (originalSystemUiVisibility == null) {
          @Suppress("DEPRECATION")
          originalSystemUiVisibility = activity.window.decorView.systemUiVisibility
        }
        if (originalStatusBarColor == null) {
          originalStatusBarColor = activity.window.statusBarColor
        }
        if (originalNavigationBarColor == null) {
          originalNavigationBarColor = activity.window.navigationBarColor
        }

        isImmersive = true

        // Must happen before hide()/attrs changes below: as long as the
        // window still "fits" system windows, it keeps reserving layout
        // space for the status/nav bars and the hide() call below can
        // silently fail to stick (bars stay put instead of disappearing).
        WindowCompat.setDecorFitsSystemWindows(activity.window, false)

        val attrs = activity.window.attributes
        // The field doesn't exist before Android 9: touching it crashes the app.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
          attrs.layoutInDisplayCutoutMode =
            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
        activity.window.attributes = attrs

        activity.window.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS)
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_TRANSLUCENT_STATUS)
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_TRANSLUCENT_NAVIGATION)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
          activity.window.insetsController?.let {
            it.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
            it.systemBarsBehavior =
              WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
          }
        } else {
          @Suppress("DEPRECATION")
          activity.window.decorView.systemUiVisibility = immersiveFlags

          @Suppress("DEPRECATION")
          activity.window.decorView.setOnSystemUiVisibilityChangeListener { visibility ->
            if (isImmersive && (visibility and android.view.View.SYSTEM_UI_FLAG_FULLSCREEN == 0)) {
              activity.window.decorView.systemUiVisibility = immersiveFlags
            }
          }
        }
        // Bars swiped in over the video sit on a dark scrim.
        AppTheme.setBarIcons(activity, false)
        invoke.resolve(JSObject())
      } catch (e: Exception) {
        invoke.reject("Error entering immersive mode: ${e.message}")
      }
    }
  }

  @Command
  fun exit(invoke: Invoke) {
    activity.runOnUiThread {
      try {
        isImmersive = false

        WindowCompat.setDecorFitsSystemWindows(activity.window, true)

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
          activity.window.insetsController?.show(
            WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars()
          )
        } else {
          @Suppress("DEPRECATION")
          activity.window.decorView.setOnSystemUiVisibilityChangeListener(null)
          @Suppress("DEPRECATION")
          activity.window.decorView.systemUiVisibility = originalSystemUiVisibility ?: 0
        }

        originalLayoutParams?.let { saved ->
          val attrs = activity.window.attributes
          attrs.flags = saved.flags
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            attrs.layoutInDisplayCutoutMode = saved.layoutInDisplayCutoutMode
          }
          activity.window.attributes = attrs
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
          activity.window.isStatusBarContrastEnforced = false
          activity.window.isNavigationBarContrastEnforced = false
        }

        originalStatusBarColor?.let { activity.window.statusBarColor = it }
        originalNavigationBarColor?.let { activity.window.navigationBarColor = it }

        AppTheme.styleBars(activity)

        activity.window.decorView.requestApplyInsets()

        invoke.resolve(JSObject())
      } catch (e: Exception) {
        invoke.reject("Error exiting immersive mode: ${e.message}")
      }
    }
  }
  
  @Command
  fun setBrightness(invoke: Invoke) {
    val args = invoke.parseArgs(LevelArgs::class.java)
    activity.runOnUiThread {
      try {
        val attrs = activity.window.attributes
        attrs.screenBrightness = args.level.coerceIn(0f, 1f)
        activity.window.attributes = attrs
        invoke.resolve(JSObject())
      } catch (e: Exception) {
        invoke.reject("Error setting brightness: ${e.message}")
      }
    }
  }

  @Command
  fun getBrightness(invoke: Invoke) {
    activity.runOnUiThread {
      try {
        val current = activity.window.attributes.screenBrightness
        val level = if (current < 0f) {
          try {
            android.provider.Settings.System.getInt(
              activity.contentResolver,
              android.provider.Settings.System.SCREEN_BRIGHTNESS
            ) / 255f
          } catch (e: Exception) {
            0.5f
          }
        } else current

        val ret = JSObject()
        ret.put("level", level.coerceIn(0f, 1f))
        invoke.resolve(ret)
      } catch (e: Exception) {
        invoke.reject("Error getting brightness: ${e.message}")
      }
    }
  }
  
  @Command
  fun setVolume(invoke: Invoke) {
    val args = invoke.parseArgs(LevelArgs::class.java)
    try {
      val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
      val index = (args.level.coerceIn(0f, 1f) * max).toInt()
      audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, index, 0)
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("Error setting volume: ${e.message}")
    }
  }

  @Command
  fun getVolume(invoke: Invoke) {
    try {
      val max = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
      val current = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC)
      val ret = JSObject()
      ret.put("level", if (max > 0) current.toFloat() / max else 0f)
      invoke.resolve(ret)
    } catch (e: Exception) {
      invoke.reject("Error getting volume: ${e.message}")
    }
  }
}