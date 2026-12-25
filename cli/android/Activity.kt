package dev.birlinn.host

import android.content.Intent
import android.os.Bundle
import android.system.Os
import dev.rune.RuneActivity

class BirlinnActivity : RuneActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        Os.setenv("BIRLINN_FILES", filesDir.absolutePath, true)
        // contacts: System.loadLibrary(nativeLibraryName())
        // contacts: bindHost(false)
        // context: System.loadLibrary(nativeLibraryName())
        // context: bindContext()
        // media: System.loadLibrary(nativeLibraryName())
        // media: BirlinnMedia.init(this)
        // subject: System.loadLibrary(nativeLibraryName())
        // subject: BirlinnSubject.init(this)
        super.onCreate(savedInstanceState)
        // icons: keepAppIcon()
        // push: BirlinnPush.ask()
        // push: if (savedInstanceState == null) BirlinnPush.tapped(intent)
    }

    // push: override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); BirlinnPush.tapped(intent) }

    // context: private external fun bindContext()

    // probes: private val probes by lazy { listOf<Probe>(/* PROBES */) }
    // binding: private external fun bindHost(active: Boolean)
    // notifications: private external fun notificationPermission(code: Int, result: Int)
    // contacts: private external fun contactsAnswered()
    // push: private external fun pushAnswered()

    override fun onResume() {
        super.onResume()
        // binding: bindHost(true)
        // contacts: contactsResumed()
        // push: pushResumed()
        // probes: probes.forEach { it.resume() }
    }

    override fun onPause() {
        // probes: probes.forEach { it.pause() }
        // binding: bindHost(false)
        super.onPause()
    }

    override fun onStop() {
        // icons: applyAppIcon()
        super.onStop()
    }

    override fun onDestroy() {
        // web: BirlinnWeb.gone(this)
        // media: BirlinnMedia.gone(this)
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        // probes: probes.firstOrNull { it.requestCode == code }?.permissionResult()
        // notifications: notificationPermission(code, results.firstOrNull() ?: 1)
        // contacts: if (code == CONTACTS_REQUEST) contactsResult(results)
        // push: if (code == pushRequest) pushResult()
    }

    /* SHARE */

    /* WEB */

    /* CONTACTS */

    /* APP_ICONS */

    /* PUSH */

    /* REVIEW */
}
