package dev.birlinn.host

import android.app.Activity
import android.content.Intent
import android.os.Bundle

// The browser tab runs in the app's task, over the activity, so a singleTop activity would start
// a second copy for the redirect. CLEAR_TOP closes the tab and hands the link to the one running,
// which gives it to Rune's on_open_url. A start from Recents keeps its flag, so Rune doesn't take
// the old link again.
class BirlinnRedirect : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        startActivity(
            Intent(Intent.ACTION_VIEW, intent.data, this, BirlinnActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                .addFlags(intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY),
        )
        finish()
    }
}
