fun showWeb(url: String, bridge: String, closeLabel: String, trust: String): Boolean {
        runOnUiThread { BirlinnWeb.show(this, url, bridge, closeLabel, trust) }
        return true
    }

    fun closeWeb(): Boolean {
        runOnUiThread { BirlinnWeb.close() }
        return true
    }

    // Custom Tabs' session extra, null for no session, asks for an in-app browser tab; a browser
    // without them opens the link as a plain view.
    fun openTab(url: String): Boolean {
        val view = Intent(Intent.ACTION_VIEW, android.net.Uri.parse(url))
            .putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
        if (view.resolveActivity(packageManager) == null) return false
        runOnUiThread {
            try { startActivity(view) }
            catch (_: android.content.ActivityNotFoundException) { }
        }
        return true
    }
