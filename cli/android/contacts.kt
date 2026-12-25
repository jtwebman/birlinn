fun contactsAccess(): String {
        if (checkSelfPermission(android.Manifest.permission.READ_CONTACTS) ==
            android.content.pm.PackageManager.PERMISSION_GRANTED) return "granted"
        // Android reports "never asked" and "don't ask again" alike, so remember that it asked.
        if (!getSharedPreferences("birlinn", MODE_PRIVATE).getBoolean("contacts.asked", false)) return "not_asked"
        return if (shouldShowRequestPermissionRationale(android.Manifest.permission.READ_CONTACTS)) "denied" else "blocked"
    }

    fun requestContacts(): Boolean {
        runOnUiThread { requestPermissions(arrayOf(android.Manifest.permission.READ_CONTACTS), CONTACTS_REQUEST) }
        return true
    }

    // The answer comes before onResume binds the activity again, so the app hears of it there.
    // An empty answer is a request Android cancelled: nobody was asked.
    private var contactsAnswer = false

    private fun contactsResult(results: IntArray) {
        if (results.isNotEmpty()) {
            getSharedPreferences("birlinn", MODE_PRIVATE).edit().putBoolean("contacts.asked", true).apply()
        }
        contactsAnswer = true
    }

    private fun contactsResumed() {
        if (contactsAnswer) {
            contactsAnswer = false
            contactsAnswered()
        }
    }

    // One row a number: contact id, name, number and 1 for a mobile label, tab separated.
    fun readContacts(): String? {
        if (contactsAccess() != "granted") return null
        val columns = arrayOf(
            android.provider.ContactsContract.CommonDataKinds.Phone.CONTACT_ID,
            android.provider.ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME,
            android.provider.ContactsContract.CommonDataKinds.Phone.NUMBER,
            android.provider.ContactsContract.CommonDataKinds.Phone.TYPE,
        )
        val rows = StringBuilder()
        val found = contentResolver.query(
            android.provider.ContactsContract.CommonDataKinds.Phone.CONTENT_URI, columns, null, null,
            android.provider.ContactsContract.CommonDataKinds.Phone.DISPLAY_NAME + " COLLATE LOCALIZED ASC",
        ) ?: return null
        found.use { cursor ->
            while (cursor.moveToNext()) {
                val clean = { text: String? -> (text ?: "").replace('\t', ' ').replace('\n', ' ') }
                val type = cursor.getInt(3)
                val mobile = type == android.provider.ContactsContract.CommonDataKinds.Phone.TYPE_MOBILE ||
                    type == android.provider.ContactsContract.CommonDataKinds.Phone.TYPE_WORK_MOBILE
                rows.append(cursor.getLong(0)).append('\t').append(clean(cursor.getString(1))).append('\t')
                    .append(clean(cursor.getString(2))).append('\t').append(if (mobile) '1' else '0').append('\n')
            }
        }
        return rows.toString()
    }

    fun openAppSettings(): Boolean {
        val details = Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
            .setData(android.net.Uri.fromParts("package", packageName, null))
        return try { startActivity(details); true }
        catch (_: android.content.ActivityNotFoundException) { false }
    }

    private companion object { const val CONTACTS_REQUEST = 0x0C0A }
