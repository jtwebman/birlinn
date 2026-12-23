private val appIcons = listOf(/* APP_ICONS */)

    fun appIcon(): String = pendingAppIcon() ?: enabledAppIcon()

    // Disabling the alias the app was opened through closes its task, so the switch waits for onStop.
    fun setAppIcon(id: String): Boolean {
        if (id !in appIcons) return false
        val preferences = getSharedPreferences("birlinn", MODE_PRIVATE).edit()
        if (id == enabledAppIcon()) preferences.remove("icon.pending") else preferences.putString("icon.pending", id)
        preferences.apply()
        return true
    }

    // The mask the device maker gives every adaptive icon, as x y pairs on a 100 by 100 canvas.
    fun appIconMask(): String? {
        val drawable = android.graphics.drawable.AdaptiveIconDrawable(
            android.graphics.drawable.ColorDrawable(), android.graphics.drawable.ColorDrawable(),
        )
        drawable.setBounds(0, 0, 100, 100)
        val points = drawable.iconMask.approximate(0.25f)
        if (points.size < 9) return null
        return (points.indices step 3).joinToString(" ") { "${points[it + 1]} ${points[it + 2]}" }
    }

    // An update that drops the chosen icon's alias leaves no launcher entry; the app's own comes back.
    private fun keepAppIcon() {
        if (appIcons.none { appIconEnabled(it) }) {
            packageManager.setComponentEnabledSetting(appIconComponent("default"),
                android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED, android.content.pm.PackageManager.DONT_KILL_APP)
        }
    }

    // Only once the task leaves the screen: a picker, chooser or Custom Tab over it stops the activity too, and
    // switching then would close the task under them and lose their answer.
    // Enables before disabling, so the launcher never sees the app with no entry.
    private fun applyAppIcon() {
        val tasks = getSystemService(android.app.ActivityManager::class.java).appTasks
        if (tasks.any { it.taskInfo.taskId == taskId && it.taskInfo.isVisible }) return
        val id = pendingAppIcon() ?: return
        getSharedPreferences("birlinn", MODE_PRIVATE).edit().remove("icon.pending").apply()
        val pm = packageManager
        pm.setComponentEnabledSetting(appIconComponent(id),
            android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED, android.content.pm.PackageManager.DONT_KILL_APP)
        for (other in appIcons) {
            if (other == id) continue
            pm.setComponentEnabledSetting(appIconComponent(other),
                android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DISABLED, android.content.pm.PackageManager.DONT_KILL_APP)
        }
    }

    private fun pendingAppIcon(): String? =
        getSharedPreferences("birlinn", MODE_PRIVATE).getString("icon.pending", null)?.takeIf { it in appIcons }

    private fun enabledAppIcon(): String = appIcons.firstOrNull { appIconEnabled(it) } ?: "default"

    private fun appIconEnabled(id: String): Boolean =
        when (packageManager.getComponentEnabledSetting(appIconComponent(id))) {
            android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_ENABLED -> true
            android.content.pm.PackageManager.COMPONENT_ENABLED_STATE_DEFAULT -> id == "default"
            else -> false
        }

    private fun appIconComponent(id: String) = android.content.ComponentName(this, "dev.birlinn.host.AppIcon_$id")
