package com.webry.caldr

import android.app.Activity
import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import android.provider.Settings
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import app.tauri.PermissionState
import app.tauri.annotation.Command
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

// Written by hand (caldr's sync, registered from src-tauri/src/sync/android.rs): restore it if
// `tauri android init` regenerates this folder.

private const val LOCAL_NETWORK = "localNetwork"
// Android 17's permission to reach devices on the local network, for apps targeting it.
private const val ACCESS_LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK"
private const val ANDROID_17 = 37

/**
 * Sync's Android side. Holds a MulticastLock while caldr is in the foreground, so mDNS discovery
 * hears other devices (Android drops multicast to save power otherwise); names the phone as its
 * owner did; asks for the local network permission Android 17 requires.
 */
@TauriPlugin(permissions = [Permission(strings = [ACCESS_LOCAL_NETWORK], alias = LOCAL_NETWORK)])
class SyncPlugin(private val activity: Activity) : Plugin(activity) {
  private val multicast: WifiManager.MulticastLock? =
    (activity.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager)
      ?.createMulticastLock("caldr discovery")
      ?.apply { setReferenceCounted(false) }

  // Loaded while caldr starts in the foreground; resumed every time it comes back.
  override fun load(webView: WebView) = hold()

  override fun onResume(activity: AppCompatActivity) = hold()

  override fun onStop(activity: AppCompatActivity) = release()

  override fun onDestroy(activity: AppCompatActivity) = release()

  private fun hold() {
    multicast?.takeUnless { it.isHeld }?.acquire()
  }

  private fun release() {
    multicast?.takeIf { it.isHeld }?.release()
  }

  /** The name the owner gave the phone in its settings, or its model. */
  @Command
  fun deviceName(invoke: Invoke) {
    val named =
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N_MR1) {
        Settings.Global.getString(activity.contentResolver, Settings.Global.DEVICE_NAME)
      } else {
        null
      }
    val answer = JSObject()
    answer.put("name", named?.takeIf { it.isNotBlank() } ?: Build.MODEL)
    invoke.resolve(answer)
  }

  /** Asks for the local network unless decided; before Android 17 every app may reach it. */
  @Command
  fun ensureLocalNetwork(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < ANDROID_17 || granted()) {
      answer(invoke, true)
    } else {
      requestPermissionForAlias(LOCAL_NETWORK, invoke, "localNetworkAnswered")
    }
  }

  @PermissionCallback
  private fun localNetworkAnswered(invoke: Invoke) = answer(invoke, granted())

  private fun granted() = getPermissionState(LOCAL_NETWORK) == PermissionState.GRANTED

  private fun answer(invoke: Invoke, granted: Boolean) {
    val answer = JSObject()
    answer.put("granted", granted)
    invoke.resolve(answer)
  }
}
