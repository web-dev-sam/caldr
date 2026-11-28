package com.webry.caldr

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

// Written by hand (debug builds' start route and handed-over scan, registered from
// src-tauri/src/dev_route.rs): restore it if `tauri android init` regenerates this folder. In
// Gradle's debug source set, so the release APK carries no trace of it.

private const val ROUTE = "route"
private const val SCAN = "scan"

/**
 * The debug APK's way in for the emulator scripts: `am start -n <package>/com.webry.caldr.MainActivity
 * --es route /week/2026-11-23` opens caldr at that page; `--es scan '<what a QR code holds>'` joins
 * that device as if the camera had scanned its pairing QR code.
 */
@TauriPlugin
class DevPlugin(private val activity: Activity) : Plugin(activity) {
  /** The `route` and `scan` extras of the intent that started caldr, those it has. */
  @Command
  fun startExtras(invoke: Invoke) {
    val answer = JSObject()
    for (name in listOf(ROUTE, SCAN)) {
      activity.intent?.getStringExtra(name)?.let { answer.put(name, it) }
    }
    invoke.resolve(answer)
  }
}
