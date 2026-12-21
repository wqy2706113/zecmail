package app.zecmail.masquerade

import android.app.Activity
import android.content.Intent
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

@InvokeArg
class ExportRequest {
    lateinit var name: String
}

// Rust stages one encrypted archive or signed public card after authorization.
// The picker supplies the only destination, with a one-use content URI grant.
@TauriPlugin
class BackupExportPlugin(private val host: Activity) : Plugin(host) {
    private val busy = AtomicBoolean(false)
    private val validName = Regex("""ZecMail-[a-f0-9]{32}\.(zmb|json)""")

    private fun source(invoke: Invoke): File {
        val name = invoke.parseArgs(ExportRequest::class.java).name
        require(validName.matches(name))
        val cache = host.cacheDir.canonicalFile
        val file = File(cache, name)
        require(file.canonicalFile == file && file.isFile && file.length() in 1L..67108864L)
        return file
    }

    @Command
    fun save(invoke: Invoke) {
        if (!busy.compareAndSet(false, true)) {
            invoke.reject("Export already in progress")
            return
        }
        host.runOnUiThread {
            try {
                val file = source(invoke)
                val picker = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = if (file.extension == "json") "application/json" else "application/octet-stream"
                    putExtra(Intent.EXTRA_TITLE, file.name)
                }
                startActivityForResult(invoke, picker, "saveResult")
            } catch (_: Exception) {
                busy.set(false)
                invoke.reject("Document picker unavailable")
            }
        }
    }

    @ActivityCallback
    fun saveResult(invoke: Invoke, result: ActivityResult) {
        val uri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || uri == null || uri.scheme != "content") {
            busy.set(false)
            invoke.resolveObject(false)
            return
        }
        Thread {
            try {
                val file = source(invoke)
                val size = file.length()
                val written = file.inputStream().use { input ->
                    val stream = requireNotNull(host.contentResolver.openOutputStream(uri, "wt"))
                    stream.use { output -> input.copyTo(output) }
                }
                check(written == size)
                invoke.resolveObject(true)
            } catch (_: Exception) {
                invoke.reject("Document export failed")
            } finally {
                busy.set(false)
            }
        }.start()
    }
}
