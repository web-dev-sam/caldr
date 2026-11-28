package com.webry.caldr

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

// Written by hand (the home zone, registered from src-tauri/src/zones/android.rs): restore it if
// `tauri android init` regenerates this folder.

/**
 * Tells caldr when the phone's time zone changes while it runs (a trip, or Settings), through the
 * system's broadcast, so the calendar moves to the new zone's clock at once.
 */
@TauriPlugin
class ZonePlugin(private val activity: Activity) : Plugin(activity) {
  private val receiver =
    object : BroadcastReceiver() {
      override fun onReceive(context: Context, intent: Intent) = trigger("zoneChanged", JSObject())
    }

  override fun load(webView: WebView) {
    // A system broadcast reaches a receiver that is not exported.
    ContextCompat.registerReceiver(
      activity.applicationContext,
      receiver,
      IntentFilter(Intent.ACTION_TIMEZONE_CHANGED),
      ContextCompat.RECEIVER_NOT_EXPORTED,
    )
  }

  override fun onDestroy(activity: AppCompatActivity) {
    // Throws when it was never registered (the page never loaded).
    runCatching { activity.applicationContext.unregisterReceiver(receiver) }
  }
}
