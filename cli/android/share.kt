fun shareText(value: String): Boolean {
        val send = android.content.Intent(android.content.Intent.ACTION_SEND)
            .setType("text/plain").putExtra(android.content.Intent.EXTRA_TEXT, value)
        val chooser = android.content.Intent.createChooser(send, null)
        if (chooser.resolveActivity(packageManager) == null) return false
        runOnUiThread {
            try { startActivity(chooser) }
            catch (_: android.content.ActivityNotFoundException) { }
        }
        return true
    }
