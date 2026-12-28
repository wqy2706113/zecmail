package app.zecmail.masquerade

import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import java.util.UUID

// This service can only acknowledge or revoke one Rust-held request. It never
// launches a miner, saves an intent for restart or touches the wallet.
class MiningLiveService : Service() {
    companion object {
        private const val CHANNEL = "zecmail-mining-v1"
        private const val ID = 5015
        private const val DISPLAY_MARKER = "app.zecmail.masquerade.MINING_DISPLAY"
        private const val START = "app.zecmail.masquerade.MINING_CONFIRM"
        private const val STOP = "app.zecmail.masquerade.MINING_STOP"
        private val format = Regex("[a-f0-9]{32}")

        fun isVisible(context: Context): Boolean {
            if (!NotificationManagerCompat.from(context).areNotificationsEnabled()) return false
            if (Build.VERSION.SDK_INT < 26) return true
            val nm = context.getSystemService(NotificationManager::class.java) ?: return false
            nm.createNotificationChannel(NotificationChannel(CHANNEL, "Zecmail · CPU mining",
                NotificationManager.IMPORTANCE_LOW))
            return (nm.getNotificationChannel(CHANNEL)?.importance ?: 0) >= NotificationManager.IMPORTANCE_LOW
        }
        fun prepare(host: Activity, locale: String, threads: Int, server: String, token: String): Boolean {
            if (threads !in 1..4 || !format.matches(token) || !isVisible(host)) return false
            val start = Intent(host, MiningLiveService::class.java).setAction(START)
                .putExtra("token", token).putExtra("lang", locale)
                .putExtra("threads", threads).putExtra("pool", server.take(40))
            ContextCompat.startForegroundService(host, start)
            return true
        }
    }

    private external fun nativeSignal(high: Long, low: Long, code: Int): Boolean
    private var active: String? = null
    private var displayMarker: String? = null
    private val main = Handler(Looper.getMainLooper())
    private var wake: PowerManager.WakeLock? = null
    private var visibleSince = 0L
    private var acknowledged = false
    private var lastWake = 0L
    override fun onBind(intent: Intent?): IBinder? = null

    private fun signal(code: Int): Boolean {
        val token = active ?: return false
        return try {
            nativeSignal(token.take(16).toULong(16).toLong(), token.takeLast(16).toULong(16).toLong(), code)
        } catch (_: LinkageError) { false }
    }
    private fun release(code: Int) {
        main.removeCallbacks(pulse)
        signal(code)
        active = null
        displayMarker = null
        wake?.let { if (it.isHeld) it.release() }
        wake = null
        stopForeground(STOP_FOREGROUND_REMOVE)
    }
    private fun finish(code: Int) { release(code); stopSelf() }
    override fun onDestroy() { release(1); super.onDestroy() }

    private val pulse = Runnable { verifyVisibility() }
    private fun verifyVisibility() {
        try {
            if (!isVisible(this)) return finish(3)
            val now = SystemClock.elapsedRealtime()
            val nm = getSystemService(NotificationManager::class.java) ?: return finish(3)
            // An old notification can briefly remain visible during a restart.
            val marker = displayMarker ?: return finish(3)
            if (nm.activeNotifications.none {
                    it.id == ID && it.notification.extras?.getString(DISPLAY_MARKER) == marker
                }) {
                if (acknowledged || now - visibleSince > 5000L) return finish(3)
                main.postDelayed(pulse, 150L)
                return
            }
            val power = getSystemService(PowerManager::class.java) ?: return finish(4)
            val battery = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
            val temp = battery?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, Int.MIN_VALUE)
            if ((temp ?: Int.MIN_VALUE) >= 420 ||
                (Build.VERSION.SDK_INT >= 29 && power.currentThermalStatus >= PowerManager.THERMAL_STATUS_SEVERE)) {
                return finish(2)
            }
            if ((temp == null || temp == Int.MIN_VALUE) && Build.VERSION.SDK_INT < 29) return finish(4)
            if (!signal(0)) return finish(1)
            acknowledged = true
            // Bounded and held only while the notification/session is alive.
            val lock = wake ?: power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Zecmail:CpuMining")
                .apply { setReferenceCounted(false) }.also { wake = it }
            if (!lock.isHeld || now - lastWake >= 30000L) {
                lock.acquire(60000L)
                lastWake = now
            }
            main.postDelayed(pulse, 2000L)
        } catch (_: Exception) { finish(4) }
    }
    private fun words(locale: String) = when (locale.substringBefore('-').lowercase()) {
        "zh" -> Triple("正在进行 CPU 挖矿", "线程", "停止挖矿")
        "ja" -> Triple("CPU マイニング中", "スレッド", "停止")
        "ko" -> Triple("CPU 채굴 중", "스레드", "중지")
        "fr" -> Triple("Minage CPU actif", "fils CPU", "Arrêter")
        "de" -> Triple("CPU-Mining aktiv", "Threads", "Stoppen")
        "it" -> Triple("Mining CPU attivo", "thread", "Interrompi")
        else -> Triple("CPU mining active", "CPU threads", "Stop mining")
    }
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val token = intent?.getStringExtra("token")
        if (intent == null || token == null || !format.matches(token)) {
            if (active == null) stopSelf(startId)
            return START_NOT_STICKY
        }
        if (intent.action != START) {
            if (token == active && intent.action == STOP) finish(1)
            else if (active == null) stopSelf(startId)
            return START_NOT_STICKY
        }
        if (active != null && active != token) release(1)
        active = token
        acknowledged = false
        visibleSince = SystemClock.elapsedRealtime()
        try {
            val (title, label, action) = words(intent.getStringExtra("lang").orEmpty())
            val threads = intent.getIntExtra("threads", 0)
            require(threads in 1..4 && isVisible(this))
            val pool = intent.getStringExtra("pool").orEmpty()
            // Independent public marker. Never put the authorization token in notification extras.
            val marker = UUID.randomUUID().toString()
            displayMarker = marker
            val stop = PendingIntent.getService(this, token.hashCode(),
                Intent(this, MiningLiveService::class.java).setAction(STOP).putExtra("token", token),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val notification = NotificationCompat.Builder(this,CHANNEL)
                .addExtras(Bundle().apply { putString(DISPLAY_MARKER, marker) })
                .setSmallIcon(android.R.drawable.stat_notify_sync)
                .setContentTitle("Zecmail · $title")
                .setContentText("$threads $label  ·  $pool")
                .setCategory(NotificationCompat.CATEGORY_SERVICE)
                .setOngoing(true).setOnlyAlertOnce(true)
                .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
                .setPriority(NotificationCompat.PRIORITY_LOW)
                .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
                .addAction(android.R.drawable.ic_delete,action,stop)
                .setDeleteIntent(stop)
            packageManager.getLaunchIntentForPackage(packageName)?.let {
                notification.setContentIntent(PendingIntent.getActivity(this,ID,it,
                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
            }
            val type = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
            ServiceCompat.startForeground(this,ID,notification.build(),type)
            main.removeCallbacks(pulse)
            main.post(pulse)
        } catch (_: Exception) { finish(4) }
        return START_NOT_STICKY
    }
}
