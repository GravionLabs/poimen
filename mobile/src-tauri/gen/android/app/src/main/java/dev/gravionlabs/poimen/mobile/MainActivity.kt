package dev.gravionlabs.poimen.mobile

import android.os.Bundle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    keepSystemAreasFree()
  }

  /**
   * Keeps the web view inside the system bars, the cutout and the keyboard: edge to edge it is not
   * resized for the keyboard, and not every system WebView reports the bars as safe areas. The
   * insets are consumed, so that the page does not keep them a second time.
   */
  private fun keepSystemAreasFree() {
    ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { view, insets ->
      val areas =
        insets.getInsets(
          WindowInsetsCompat.Type.systemBars() or
            WindowInsetsCompat.Type.displayCutout() or
            WindowInsetsCompat.Type.ime(),
        )
      view.setPadding(areas.left, areas.top, areas.right, areas.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }
}
