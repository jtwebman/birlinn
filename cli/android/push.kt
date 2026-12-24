    // Android 13 asks for POST_NOTIFICATIONS; before it only the settings turn notifications off.
    fun pushPermission(): String {
        if (getSystemService(android.app.NotificationManager::class.java).areNotificationsEnabled()) return "granted"
        if (android.os.Build.VERSION.SDK_INT < 33) return "blocked"
        // Android reports "never asked", a dismissed prompt and "don't ask again" alike; only a refusal
        // shows a rationale, so remember one.
        if (!getSharedPreferences("birlinn", MODE_PRIVATE).getBoolean("push.refused", false)) return "not_asked"
        return if (shouldShowRequestPermissionRationale(android.Manifest.permission.POST_NOTIFICATIONS)) "denied" else "blocked"
    }

    fun requestPush(): Boolean {
        if (android.os.Build.VERSION.SDK_INT < 33) return false
        runOnUiThread { requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), pushRequest) }
        return true
    }

    // The answer comes before onResume binds the activity again, so the app hears of it there.
    private var pushAnswer = false
    private val pushRequest = 0x0B0B

    private fun pushResult() {
        if (shouldShowRequestPermissionRationale(android.Manifest.permission.POST_NOTIFICATIONS)) {
            getSharedPreferences("birlinn", MODE_PRIVATE).edit().putBoolean("push.refused", true).apply()
        }
        pushAnswer = true
    }

    private fun pushResumed() {
        if (pushAnswer) {
            pushAnswer = false
            pushAnswered()
        }
    }

    fun openPushSettings(): Boolean {
        val settings = Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
            .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, packageName)
        return try { startActivity(settings); true }
        catch (_: android.content.ActivityNotFoundException) { false }
    }
