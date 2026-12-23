fun showWeb(url: String, bridge: String, closeLabel: String, trust: String): Boolean {
        runOnUiThread { BirlinnWeb.show(this, url, bridge, closeLabel, trust) }
        return true
    }

    fun closeWeb(): Boolean {
        runOnUiThread { BirlinnWeb.close() }
        return true
    }

    // Custom Tabs' session extra, null for no session, asks for an in-app browser tab; a browser
    // without them opens the link as a plain view. Only web links: the page may choose the link.
    // Package visibility hides browsers from resolveActivity, so start it and catch instead.
    fun openTab(url: String): Boolean {
        val uri = android.net.Uri.parse(url)
        if (uri.scheme != "https" && uri.scheme != "http") return false
        val view = Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE)
            .putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
        return try { startActivity(view); true }
        catch (_: android.content.ActivityNotFoundException) { false }
    }
