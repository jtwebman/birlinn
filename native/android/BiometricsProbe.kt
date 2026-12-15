package dev.birlinn.host

import android.Manifest
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal

class BiometricsProbe(host: BirlinnActivity) : Probe(host, 3, Manifest.permission.USE_BIOMETRIC) {
    private val types = BiometricManager.Authenticators.BIOMETRIC_STRONG
    private var current: CancellationSignal? = null

    override fun supported() = host.getSystemService(BiometricManager::class.java)
        ?.canAuthenticate(types) == BiometricManager.BIOMETRIC_SUCCESS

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
