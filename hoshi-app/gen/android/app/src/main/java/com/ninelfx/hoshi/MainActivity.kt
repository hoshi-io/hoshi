package com.ninelfx.hoshi

import android.content.Context
import android.os.Bundle
import android.graphics.Color
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // Before any Rust code runs: HTTPS verification needs a context (see android_tls.rs).
    System.loadLibrary("hoshii_lib")
    initTls(applicationContext)
    setTheme(AppTheme.style(this))
    val bars =
      if (AppTheme.isLight(this)) SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
      else SystemBarStyle.dark(Color.TRANSPARENT)
    if (AppTheme.drawsBehindBars) enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
    else AppTheme.styleBars(this)
    super.onCreate(savedInstanceState)
  }

  private external fun initTls(context: Context)
}