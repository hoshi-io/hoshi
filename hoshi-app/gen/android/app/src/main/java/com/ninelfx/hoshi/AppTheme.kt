package com.ninelfx.hoshi

import android.app.Activity
import android.content.Context
import android.graphics.Color
import android.os.Build
import androidx.core.view.WindowCompat

/** The app's own theme, kept natively because the splash and first frames come before the page can say it. */
object AppTheme {
  private const val PREFS = "app_theme"
  private const val KEY = "theme"

  /** Before Android 9 the page can't know the bars' height (env(safe-area-inset-*) is 0). */
  val drawsBehindBars = Build.VERSION.SDK_INT >= Build.VERSION_CODES.P

  private fun current(context: Context) =
    context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null) ?: "dark"

  fun isLight(context: Context) = current(context) == "light"

  fun style(context: Context) = when (current(context)) {
    "light" -> R.style.Theme_hoshi_app_Light
    "oled" -> R.style.Theme_hoshi_app_Oled
    else -> R.style.Theme_hoshi_app
  }

  fun background(context: Context) = when (current(context)) {
    "light" -> context.getColor(R.color.background_light)
    "oled" -> Color.BLACK
    else -> context.getColor(R.color.background_dark)
  }

  fun save(activity: Activity, theme: String) {
    activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, theme).apply()
    // The system remembers this one for the next launch.
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      activity.splashScreen.setSplashScreenTheme(style(activity))
    }
  }

  fun styleBars(activity: Activity) {
    val light = isLight(activity)
    setBarIcons(activity, light)
    if (drawsBehindBars) return
    activity.window.statusBarColor = background(activity)
    // Before Android 8 the navigation buttons are always white.
    activity.window.navigationBarColor =
      if (light && Build.VERSION.SDK_INT < Build.VERSION_CODES.O) Color.BLACK else background(activity)
  }

  fun setBarIcons(activity: Activity, dark: Boolean) {
    WindowCompat.getInsetsController(activity.window, activity.window.decorView).apply {
      isAppearanceLightStatusBars = dark
      isAppearanceLightNavigationBars = dark
    }
  }
}
