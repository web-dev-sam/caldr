package com.webry.caldr

import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    followTheme()
    super.onCreate(savedInstanceState)
  }

  // The manifest keeps the activity through a uiMode change (night mode switched while caldr runs), so
  // nothing recreates it: the bars' icons were chosen once, in onCreate, and stayed dark on the night
  // page. Choose them again for the new theme.
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    followTheme()
  }

  // enableEdgeToEdge picks light or dark bar icons from the night mode at the time it runs.
  private fun followTheme() {
    enableEdgeToEdge()
    // The page paints behind the bars itself; the system's scrim behind the 3-button navigation bar
    // would only lay a band of its own colour over it. (enableEdgeToEdge turns it on each time.)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      window.isNavigationBarContrastEnforced = false
    }
  }
}
