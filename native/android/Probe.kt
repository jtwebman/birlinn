package dev.birlinn.host

import android.content.pm.PackageManager

// The public service accepts a request only on a tap. An Android permission
// result can arrive before onResume, so defer access until both have happened.
abstract class Probe(protected val host: BirlinnActivity, private val id: Int, private val permission: String) {
    companion object {
        const val READY = 0
        const val ASK = 1
        const val DENIED = 2
        const val ABSENT = 3
        const val STARTING = 4
        const val UNAVAILABLE = 5
        const val COMPLETED = 6
        const val SETUP_REQUIRED = 7
    }

    val requestCode = 4200 + id
    private var foreground = false
    private var asking = false
    private var pending = false
    private var denied = false
    private external fun publish(id: Int, status: Int)
    private fun allowed() = host.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    protected abstract fun availability(): Int
    private fun checkAvailability(): Int = runCatching { availability() }.getOrDefault(UNAVAILABLE)
    protected abstract fun open()
    protected abstract fun close()

    protected fun report(status: Int) {
        if (foreground) publish(id, status)
    }

    fun resume() {
        foreground = true
        if (asking) return report(STARTING)
        val state = checkAvailability()
        if (state != READY) {
            pending = false
            return report(state)
        }
        when {
            pending -> access()
            allowed() -> report(READY)
            else -> report(if (denied) DENIED else ASK)
        }
    }

    fun pause() {
        if (!asking) report(UNAVAILABLE)
        foreground = false
        close()
    }

    fun begin() {
        host.runOnUiThread {
            if (!foreground) return@runOnUiThread publish(id, UNAVAILABLE)
            if (asking) return@runOnUiThread
            val state = checkAvailability()
            when {
                state != READY -> report(state)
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
