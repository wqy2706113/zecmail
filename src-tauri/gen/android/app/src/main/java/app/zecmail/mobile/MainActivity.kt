package app.zecmail.mobile

import android.os.Bundle
import android.view.WindowManager
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // The recovery phrase is shown on screen: keep it out of screenshots, screen
    // recordings and the recent-apps view. Debug builds leave this off so that
    // tests can take screenshots.
    if (!BuildConfig.DEBUG) {
      window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
  }
}
