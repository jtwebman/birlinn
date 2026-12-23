package dev.birlinn.host

import android.content.Intent
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage

class BirlinnPushService : FirebaseMessagingService() {
    override fun onNewToken(token: String) {
        // FCM can start the process for this alone, before an activity loads the app's library;
        // the next onCreate asks again.
        try { BirlinnPush.token(token) } catch (_: UnsatisfiedLinkError) { }
    }

    // FCM calls this for a message with a notification payload only while the app is in the
    // foreground, and for a data-only one at any time.
    override fun onMessageReceived(message: RemoteMessage) {
        val data = message.data.entries.toList()
        BirlinnPush.receive(data.map { it.key }.toTypedArray(), data.map { it.value }.toTypedArray())
    }
}

object BirlinnPush {
    @JvmStatic external fun token(token: String)
    @JvmStatic external fun tap(keys: Array<String>, values: Array<String>)
    @JvmStatic external fun received(keys: Array<String>, values: Array<String>)

    private val held = ArrayDeque<Pair<Array<String>, Array<String>>>()

    // A data-only message can start the process with no activity, so before the app's library is
    // loaded; it waits here for ask(), which the activity calls once it is.
    @Synchronized fun receive(keys: Array<String>, values: Array<String>) {
        try {
            received(keys, values)
        } catch (_: UnsatisfiedLinkError) {
            if (held.size == 64) held.removeFirst()
            held.addLast(keys to values)
        }
    }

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
        synchronized(this) {
            while (held.isNotEmpty()) held.removeFirst().let { received(it.first, it.second) }
        }
        FirebaseMessaging.getInstance().token.addOnSuccessListener { token(it) }
    }
}
