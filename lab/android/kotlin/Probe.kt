package dev.birlinn.lab

import android.content.pm.PackageManager

class LabActivity : Host() {
    private val probes by lazy { listOf<Probe>(/* PROBES */) }

    override fun onResume() {
        super.onResume()
        probes.forEach { it.resume() }
    }

    override fun onPause() {
        probes.forEach { it.pause() }
        super.onPause()
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        probes.firstOrNull { it.requestCode == code }?.permissionResult()
    }
}

// The public service accepts a request only on a tap. An Android permission
// result can arrive before onResume, so defer access until both have happened.
abstract class Probe(protected val host: LabActivity, private val id: Int, private val permission: String) {
    companion object {
        const val READY = 0
        const val ASK = 1
        const val DENIED = 2
        const val ABSENT = 3
        const val STARTING = 4
        const val UNAVAILABLE = 5
        const val FIX_RECEIVED = 6
    }

    val requestCode = 4200 + id
    private var foreground = false
    private var asking = false
    private var pending = false
    private var denied = false
    private external fun publish(id: Int, status: Int)
    private fun allowed() = host.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    protected abstract fun supported(): Boolean
    protected abstract fun open()
    protected abstract fun close()

    protected fun report(status: Int) {
        if (foreground) publish(id, status)
    }

    fun resume() {
        foreground = true
        when {
            asking -> report(STARTING)
            pending -> access()
            !supported() -> report(ABSENT)
            allowed() -> report(READY)
            else -> report(if (denied) DENIED else ASK)
        }
    }

    fun pause() {
        foreground = false
        close()
    }

    fun begin() {
        host.runOnUiThread {
            if (!foreground || asking) return@runOnUiThread
            when {
                !supported() -> report(ABSENT)
                allowed() -> access()
                else -> {
                    asking = true
                    host.requestPermissions(arrayOf(permission), requestCode)
                }
            }
        }
    }

    fun permissionResult() {
        if (!asking) return
        asking = false
        denied = !allowed()
        pending = !denied
        if (foreground) resume()
    }

    private fun access() {
        pending = false
        if (!allowed()) {
            report(DENIED)
            return
        }
        report(STARTING)
        try {
            open()
        } catch (_: Exception) {
            close()
            report(UNAVAILABLE)
        }
    }
}
