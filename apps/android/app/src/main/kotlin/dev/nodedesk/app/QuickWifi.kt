package dev.nodedesk.app

import android.content.Context
import android.net.wifi.WifiManager
import android.os.Build
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalContext

/**
 * The Wi-Fi of a phone sleeps between two packets, and each click and each picture waits until it wakes up. While a PC
 * is on the screen, it stays awake. Android ends this by itself while the app is not in front or the screen is off.
 */
@Composable
fun QuickWifi(on: Boolean) {
    val context = LocalContext.current.applicationContext
    DisposableEffect(on) {
        val lock = if (on) context.quickWifi() else null
        onDispose { lock?.release() }
    }
}

private fun Context.quickWifi(): WifiManager.WifiLock? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
    val wifi = getSystemService(WifiManager::class.java) ?: return null
    val lock = wifi.createWifiLock(WifiManager.WIFI_MODE_FULL_LOW_LATENCY, "nodedesk:picture")
    // Without it the phone is only slower.
    return lock.takeIf { runCatching { it.setReferenceCounted(false); it.acquire() }.isSuccess }
}
