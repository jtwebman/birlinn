    // Play's in-app review needs the Play Store to show anything.
    fun reviewAvailable(): Boolean = try {
        packageManager.getPackageInfo("com.android.vending", 0); true
    } catch (_: android.content.pm.PackageManager.NameNotFoundException) { false }

    // Play decides whether its dialog shows and never says, so nothing waits for an answer.
    fun requestReview(): Boolean {
        val manager = com.google.android.play.core.review.ReviewManagerFactory.create(this)
        manager.requestReviewFlow().addOnCompleteListener { task ->
            if (task.isSuccessful && !isFinishing) manager.launchReviewFlow(this, task.result)
        }
        return true
    }
