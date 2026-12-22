package dev.birlinn.host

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

    fun ask() {
        FirebaseMessaging.getInstance().token.addOnSuccessListener { token(it) }
    }
}
