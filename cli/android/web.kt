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
    // Start it and catch: with no browser there is nothing to start.
    fun openTab(url: String): Boolean = tab(url, false)

    // Ephemeral: the tab keeps no cookies or history from the browser, nor gives it any, as
    // androidx.browser's CustomTabsIntent.EXTRA_ENABLE_EPHEMERAL_BROWSING asks.
    fun openAuth(url: String): Boolean = tab(url, true)

    // A sign-in opens in Chrome's Auth Tab where the browser has one, as androidx.browser's
    // AuthTabIntent: the tab catches the redirect scheme itself and gives the URL back as this
    // activity's result. Elsewhere the private Custom Tab, whose redirect comes through
    // BirlinnRedirect. Empty with no single redirect scheme in birlinn.toml.
    private val authScheme = "{{auth_scheme}}"
    private val authRequest = 0x0A07

    private fun tab(url: String, ephemeral: Boolean): Boolean {
        val uri = android.net.Uri.parse(url)
        if (uri.scheme != "https" && uri.scheme != "http") return false
        val view = Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE)
            .putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) })
        if (ephemeral) view.putExtra("androidx.browser.customtabs.extra.ENABLE_EPHEMERAL_BROWSING", true)
        return try {
            if (ephemeral && authScheme.isNotEmpty() && authTab(view)) {
                view.putExtra("androidx.browser.auth.extra.LAUNCH_AUTH_TAB", true)
                    .putExtra("androidx.browser.auth.extra.REDIRECT_SCHEME", authScheme)
                startActivityForResult(view, authRequest)
            } else {
                startActivity(view)
            }
            true
        } catch (_: android.content.ActivityNotFoundException) { false }
    }

    // flutter_web_auth_2's rule for a private sign-in: the Auth Tab only from the browser version
    // that keeps it ephemeral, and for any browser it doesn't know. One that has no Auth Tab opens
    // a plain Custom Tab and the redirect still comes through BirlinnRedirect.
    private fun authTab(view: Intent): Boolean {
        val browser = packageManager.resolveActivity(view, android.content.pm.PackageManager.MATCH_DEFAULT_ONLY)
            ?.activityInfo?.packageName ?: return true
        // With no default browser the chooser answers, and any browser may be picked.
        if (browser == "android") return false
        val major = try {
            packageManager.getPackageInfo(browser, 0).versionName?.substringBefore('.')?.toIntOrNull()
        } catch (_: Exception) { null } ?: 0
        return when (browser) {
            "com.android.chrome", "com.chrome.beta", "com.chrome.dev", "com.microsoft.emmx" -> major >= 141
            "com.sec.android.app.sbrowser" -> major >= 28
            "org.mozilla.firefox" -> major >= 143
            else -> true
        }
    }

    // The Auth Tab's redirect reaches Rune's on_open_url as a link opened in the app would. A
    // closed tab answers RESULT_CANCELED and, as with the Custom Tab, tells the app nothing.
    @Suppress("DEPRECATION")
    @Deprecated("Deprecated in Android 11; Rune's activity has no AndroidX result API.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode != authRequest) return super.onActivityResult(requestCode, resultCode, data)
        val url = data?.data
        if (resultCode == RESULT_OK && url != null) dispatchViewIntent(Intent(Intent.ACTION_VIEW, url))
    }
