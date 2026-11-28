package com.webry.caldr

import android.app.Activity
import android.view.HapticFeedbackConstants
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin

// Written by hand (the grid's haptic tick, registered from src-tauri/src/haptic.rs): restore it if
// `tauri android init` regenerates this folder.

/**
 * The tick of the grid's gestures, as the activity's haptic feedback: it follows the phone's touch
 * feedback setting, needs no VIBRATE permission, and, unlike the page's `navigator.vibrate`, comes
 * before the page has had a tap.
 */
@TauriPlugin
class HapticPlugin(private val activity: Activity) : Plugin(activity) {
  @Command
  fun tick(invoke: Invoke) {
    activity.runOnUiThread {
      activity.window.decorView.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
      invoke.resolve()
    }
  }
}
