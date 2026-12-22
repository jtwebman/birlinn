package dev.birlinn.host

import android.content.Intent
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService

class BirlinnPushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        // FCM can start the process for this alone, before an activity loads the app's library;
        // the next onCreate asks again.
        try { BirlinnPush.token(token) } catch (_: UnsatisfiedLinkError) { }
    }
}

object BirlinnPush {
    @JvmStatic external fun token(token: String)
    @JvmStatic external fun tap(keys: Array<String>, values: Array<String>)

    // FCM opens the app from a tapped notification with the message's data as string extras,
    // beside its own google.* ones.
    fun tapped(intent: Intent?) {
        val extras = intent?.extras ?: return
        if ((intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return
        if (extras.getString("google.message_id") == null) return
        val keys = extras.keySet().filter {
            !it.startsWith("google.") && it != "from" && it != "collapse_key" && extras.getString(it) != null
        }
        tap(keys.toTypedArray(), keys.map { extras.getString(it)!! }.toTypedArray())
    }

    fun ask() {
        FirebaseMessaging.getInstance().token.addOnSuccessListener { token(it) }
    }
}
