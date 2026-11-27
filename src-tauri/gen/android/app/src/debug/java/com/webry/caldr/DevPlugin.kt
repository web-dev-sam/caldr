package com.webry.caldr

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

// Written by hand (debug builds' start route, registered from src-tauri/src/dev_route.rs): restore it
// if `tauri android init` regenerates this folder. In Gradle's debug source set, so the release APK
// carries no trace of it.

private const val ROUTE = "route"

/**
 * The debug APK's way in for the emulator scripts: `am start -n <package>/com.webry.caldr.MainActivity
 * --es route /week/2026-11-23` opens caldr at that page.
 */
@TauriPlugin
class DevPlugin(private val activity: Activity) : Plugin(activity) {
  /** The `route` extra of the intent that started caldr, if any. */
  @Command
  fun startRoute(invoke: Invoke) {
    val answer = JSObject()
    activity.intent?.getStringExtra(ROUTE)?.let { answer.put(ROUTE, it) }
    invoke.resolve(answer)
  }
}
