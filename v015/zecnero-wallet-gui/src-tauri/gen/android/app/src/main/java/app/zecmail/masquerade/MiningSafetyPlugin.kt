package app.zecmail.masquerade

import android.Manifest
import android.app.Activity
import android.app.ActivityManager
import android.app.KeyguardManager
import android.content.DialogInterface
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.view.MotionEvent
import android.view.WindowManager
import androidx.annotation.Keep
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@Keep
@InvokeArg
class MiningAuthorization {
    lateinit var server: String
    lateinit var payout: String
    lateinit var login: String
    lateinit var worker: String
    lateinit var mode: String
    lateinit var locale: String
    lateinit var token: String
    var tls: Boolean = false
    var threads: Int = 0

    // Rust validates the destination and pool. Only display the exact ASCII
    // values from that review, without control characters or hidden suffixes.
    fun valid(): Boolean =
        token.matches(Regex("[a-f0-9]{32}")) && threads in 1..4 &&
        mode in setOf("pool", "solo") && server.matches(Regex("[a-z0-9.-]{1,253}:[0-9]{1,5}")) &&
        worker.matches(Regex("[a-zA-Z0-9_-]{1,32}")) &&
        payout.matches(Regex("[a-zA-Z0-9]{1,512}")) &&
        (login == payout || login == "$payout.$worker")
}

@Keep
@TauriPlugin(permissions = [
    Permission(alias = "notifications", strings = [Manifest.permission.POST_NOTIFICATIONS])
])
class MiningSafetyPlugin(private val host: Activity) : Plugin(host) {
    private val main = Handler(Looper.getMainLooper())
    private val executable = File(host.applicationInfo.nativeLibraryDir, "libzecmailminer.so")
    private val cpu = listOf(
        if (Build.VERSION.SDK_INT >= 31) Build.SOC_MODEL else "",
        Build.HARDWARE, "ARM64"
    ).first { it.isNotBlank() && !it.equals("unknown", true) }

    // All pending state is confined to the Android main thread. A notification
    // permission grant can only open the review, never approve or start a job.
    private class Pending(val call: Invoke, val args: MiningAuthorization) {
        val expires = SystemClock.elapsedRealtime() + 60_000L
        var askingPermission = false
        var dialog: AlertDialog? = null
    }
    private var pending: Pending? = null
    private val timeout = Runnable { pending?.let { finish(it, "denied") } }

    private fun reply(call: Invoke, error: String, epoch: String = "") {
        call.resolveObject(mapOf(
            "cpu" to cpu, "path" to executable.absolutePath,
            "error" to error, "epoch" to epoch
        ))
    }

    private fun finish(request: Pending, error: String) {
        if (pending !== request) return
        pending = null
        main.removeCallbacks(timeout)
        request.dialog?.dismiss()
        reply(request.call, error, if (error.isEmpty()) request.args.token else "")
    }

    private fun resumed(): Boolean =
        !host.isFinishing && !host.isDestroyed &&
        (host as? LifecycleOwner)?.lifecycle?.currentState == Lifecycle.State.RESUMED

    private fun hasPermission(): Boolean =
        Build.VERSION.SDK_INT < 33 ||
        host.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    private fun present(): Boolean =
        executable.isAbsolute && executable.isFile && executable.canExecute()

    // Recheck immediately before preparing the service. Screen/Activity state
    // gates the initial consent only. Thermal protection continues in the service.
    private fun preflight(): String {
        val power = host.getSystemService(PowerManager::class.java) ?: return "unavailable"
        val keyguard = host.getSystemService(KeyguardManager::class.java) ?: return "unavailable"
        if (!resumed() || !power.isInteractive || keyguard.isKeyguardLocked || keyguard.isDeviceLocked)
            return "background"
        if (!present()) return "unavailable"
        if (Build.VERSION.SDK_INT >= 29 &&
            power.currentThermalStatus >= PowerManager.THERMAL_STATUS_SEVERE) return "hot"
        val battery = host.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        val temp = battery?.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, Int.MIN_VALUE)
        if (temp != null && temp >= 420) return "hot"
        if ((temp == null || temp == Int.MIN_VALUE) && Build.VERSION.SDK_INT < 29) return "unavailable"
        val memory = ActivityManager.MemoryInfo()
        val manager = host.getSystemService(ActivityManager::class.java) ?: return "unavailable"
        manager.getMemoryInfo(memory)
        if (memory.lowMemory || memory.availMem < 650L * 1024 * 1024) return "memory"
        return ""
    }

    @Command
    fun info(invoke: Invoke) {
        reply(invoke, if (present()) "" else "unavailable")
    }

    @Command
    fun authorize(invoke: Invoke) {
        host.runOnUiThread {
            if (pending != null) return@runOnUiThread reply(invoke, "denied")
            val args = try {
                invoke.parseArgs(MiningAuthorization::class.java).also { require(it.valid()) }
            } catch (_: Exception) {
                return@runOnUiThread reply(invoke, "denied")
            }
            val request = Pending(invoke, args)
            pending = request
            main.postDelayed(timeout, 60_000L)
            try {
                val error = preflight()
                when {
                    error.isNotEmpty() -> finish(request, error)
                    !hasPermission() -> {
                        request.askingPermission = true
                        requestPermissionForAlias("notifications", invoke, "notificationResult")
                    }
                    else -> review(request)
                }
            } catch (_: Exception) {
                finish(request, "unavailable")
            }
        }
    }

    @PermissionCallback
    fun notificationResult(invoke: Invoke) {
        host.runOnUiThread {
            val request = pending ?: return@runOnUiThread
            if (request.call !== invoke || !request.askingPermission) return@runOnUiThread
            request.askingPermission = false
            if (!hasPermission()) finish(request, "notifications")
            else main.post { if (resumed()) review(request) }
        }
    }

    override fun onResume() {
        // Permission results can precede the Activity's RESUMED transition.
        main.post { pending?.let { if (resumed()) review(it) } }
    }

    override fun onPause() {
        pending?.let { if (!it.askingPermission) finish(it, "background") }
    }

    override fun onStop() { pending?.let { finish(it, "background") } }
    override fun onDestroy(activity: AppCompatActivity) { pending?.let { finish(it, "background") } }

    private fun review(request: Pending) {
        if (request !== pending || request.askingPermission || request.dialog != null) return
        try {
            if (!hasPermission() || !MiningLiveService.isVisible(host)) return finish(request, "notifications")
            val error = preflight()
            if (error.isNotEmpty()) return finish(request, error)
            val a = request.args
            val copy = words(a.locale)
            val details = listOf(
                copy.notice,
                copy.pool + " · " + a.mode.uppercase() + (if (a.tls) " · TLS" else " · TCP") + "\n" + a.server,
                copy.threads + " · " + a.threads + "\n" + copy.worker + " · " + a.worker,
                copy.payout + "\n" + a.payout,
                copy.login + "\n" + a.login
            )
            val dialog = AlertDialog.Builder(host)
                .setTitle(copy.title)
                .setMessage(details.joinToString("\n\n"))
                .setNegativeButton(android.R.string.cancel) { _, _ -> finish(request, "denied") }
                .setPositiveButton(copy.start, null)
                .setOnCancelListener { finish(request, "denied") }
                .create()
            request.dialog = dialog
            dialog.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            dialog.setOnDismissListener { finish(request, "denied") }
            dialog.show()
            val button = dialog.getButton(DialogInterface.BUTTON_POSITIVE)
            button.filterTouchesWhenObscured = true
            button.setOnTouchListener { _, e ->
                val partial = Build.VERSION.SDK_INT >= 29 &&
                    e.flags and MotionEvent.FLAG_WINDOW_IS_PARTIALLY_OBSCURED != 0
                if (partial) finish(request, "denied")
                partial
            }
            button.setOnClickListener { approve(request) }
        } catch (_: Exception) {
            finish(request, "unavailable")
        }
    }

    private fun approve(request: Pending) {
        if (request !== pending) return
        val dialog = request.dialog
        if (dialog == null || !dialog.isShowing || dialog.window?.decorView?.hasWindowFocus() != true ||
            SystemClock.elapsedRealtime() >= request.expires) return finish(request, "denied")
        val a = request.args
        val error = try {
            val reason = preflight()
            when {
                reason.isNotEmpty() -> reason
                !hasPermission() || !MiningLiveService.isVisible(host) -> "notifications"
                !MiningLiveService.prepare(host, a.locale, a.threads, a.server, a.token) -> "unavailable"
                else -> ""
            }
        } catch (_: Exception) {
            "unavailable"
        }
        finish(request, error)
    }

    private class Copy(
        val title: String, val start: String, val pool: String, val threads: String,
        val worker: String, val payout: String, val login: String, val notice: String
    )

    private fun words(locale: String): Copy = when (locale.substringBefore('-').lowercase()) {
        "zh" -> Copy("在本机开始 CPU 挖矿？", "开始挖矿", "矿池", "线程", "矿机名", "收款地址", "矿池登录名",
            "挖矿会发热并消耗电量。切到后台、锁屏或电量低时仍会继续。过热时自动停止。可随时在常驻通知中点按「停止」。")
        "ja" -> Copy("この端末で CPU マイニングを開始？", "開始", "プール", "スレッド", "ワーカー", "受取アドレス", "ログイン名",
            "発熱と電力消費が増えます。バックグラウンド、画面ロック中、電池残量が少ない時も続きます。過熱時は自動停止します。常駐通知からいつでも停止できます。")
        "ko" -> Copy("이 기기에서 CPU 채굴을 시작할까요?", "채굴 시작", "채굴 풀", "스레드", "워커", "수령 주소", "풀 로그인",
            "기기가 뜨거워지고 배터리 소모가 늘어납니다. 백그라운드, 화면 잠금, 배터리 부족 시에도 채굴이 계속됩니다. 과열되면 자동으로 중지됩니다. 상시 알림에서 언제든 중지할 수 있습니다.")
        "de" -> Copy("CPU-Mining auf diesem Gerät starten?", "Starten", "Pool", "Threads", "Worker", "Auszahlungsadresse", "Pool-Login",
            "Mining erzeugt Wärme und verbraucht Strom. Es läuft im Hintergrund, bei gesperrtem Bildschirm und bei niedrigem Akkustand weiter. Bei Überhitzung stoppt es automatisch. Du kannst es über die dauerhafte Benachrichtigung stoppen.")
        "fr" -> Copy("Miner sur le processeur de ce téléphone ?", "Démarrer", "Pool", "Fils CPU", "Worker", "Adresse de paiement", "Identifiant du pool",
            "Le minage chauffe le téléphone et consomme de l’énergie. Il continue en arrière-plan, écran verrouillé et batterie faible. Il s’arrête en cas de surchauffe. Utilisez la notification permanente pour l’arrêter.")
        "it" -> Copy("Avviare il mining sulla CPU del dispositivo?", "Avvia", "Pool", "Thread", "Worker", "Indirizzo di pagamento", "Accesso al pool",
            "Il mining genera calore e consuma energia. Continua in background, con lo schermo bloccato e con la batteria scarica. Si ferma se il dispositivo si surriscalda. Puoi interromperlo dalla notifica permanente.")
        else -> Copy("Start CPU mining on this device?", "Start mining", "Pool", "CPU threads", "Worker", "Payout address", "Pool login",
            "Mining uses battery power and generates heat. It continues in the background, with the screen locked and at low battery. It stops if the device overheats. Use the ongoing notification to stop at any time.")
    }
}
