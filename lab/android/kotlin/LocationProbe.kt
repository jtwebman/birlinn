package dev.birlinn.lab

import android.Manifest
import android.annotation.SuppressLint
import android.location.LocationManager
import android.os.CancellationSignal

class LocationProbe(host: LabActivity) : Probe(host, 2, Manifest.permission.ACCESS_COARSE_LOCATION) {
    private val manager = host.getSystemService(LocationManager::class.java)
    private var current: CancellationSignal? = null

    override fun supported() = manager?.hasProvider(LocationManager.NETWORK_PROVIDER) == true

    @SuppressLint("MissingPermission")
    override fun open() {
        val service = manager ?: return report(ABSENT)
        if (!service.isProviderEnabled(LocationManager.NETWORK_PROVIDER)) return report(UNAVAILABLE)
        val request = CancellationSignal()
        current = request
        host.window.decorView.postDelayed({
            if (current === request) {
                close()
                report(UNAVAILABLE)
            }
        }, 15000)
        service.getCurrentLocation(LocationManager.NETWORK_PROVIDER, request, host.mainExecutor) {
            if (current === request) {
                current = null
                // Only publish whether a fix was received. Never send coordinates to Rust.
                report(if (it == null) UNAVAILABLE else FIX_RECEIVED)
            }
        }
    }

    override fun close() {
        val previous = current
        current = null
        previous?.cancel()
    }
}
