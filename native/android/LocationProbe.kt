package dev.birlinn.host

import android.Manifest
import android.annotation.SuppressLint
import android.location.LocationManager
import android.os.CancellationSignal

class LocationProbe(host: BirlinnActivity) : Probe(host, 2, Manifest.permission.ACCESS_COARSE_LOCATION) {
    private external fun wantsCoordinates(): Boolean
    private external fun deliver(latitude: Double, longitude: Double)
    private val manager = host.getSystemService(LocationManager::class.java)
    private var current: CancellationSignal? = null

    override fun availability() =
        if (manager?.hasProvider(LocationManager.NETWORK_PROVIDER) == true) READY else ABSENT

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
                if (it != null && wantsCoordinates()) deliver(it.latitude, it.longitude)
                report(if (it == null) UNAVAILABLE else COMPLETED)
            }
        }
    }

    override fun close() {
        val previous = current
        current = null
        previous?.cancel()
    }
}
