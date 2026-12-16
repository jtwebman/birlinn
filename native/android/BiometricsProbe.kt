package dev.birlinn.host

import android.Manifest
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal

class BiometricsProbe(host: BirlinnActivity) : Probe(host, 3, Manifest.permission.USE_BIOMETRIC) {
    private val types = BiometricManager.Authenticators.BIOMETRIC_STRONG
    private var current: CancellationSignal? = null

    override fun availability(): Int {
        val manager = host.getSystemService(BiometricManager::class.java) ?: return UNAVAILABLE
        return when (manager.canAuthenticate(types)) {
            BiometricManager.BIOMETRIC_SUCCESS -> READY
            BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> SETUP_REQUIRED
            BiometricManager.BIOMETRIC_ERROR_NO_HARDWARE -> ABSENT
            else -> UNAVAILABLE
        }
    }

    override fun open() {
        val signal = CancellationSignal()
        current = signal
        val appName = host.applicationInfo.loadLabel(host.packageManager)
        val prompt = BiometricPrompt.Builder(host)
            .setAllowedAuthenticators(types)
            .setTitle(appName)
            .setNegativeButton(host.getString(android.R.string.cancel), host.mainExecutor) { _, _ ->
                if (current === signal) {
                    current = null
                    report(READY)
                }
            }.build()
        prompt.authenticate(signal, host.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                if (current === signal) {
                    current = null
                    report(COMPLETED)
                }
            }
            override fun onAuthenticationError(code: Int, detail: CharSequence) {
                if (current === signal) {
                    current = null
                    report(UNAVAILABLE)
                }
            }
        })
    }

    override fun close() {
        val signal = current
        current = null
        signal?.cancel()
    }
}
