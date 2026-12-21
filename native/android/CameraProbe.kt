package dev.birlinn.host

import android.Manifest
import android.annotation.SuppressLint
import android.app.AlertDialog
import android.graphics.SurfaceTexture
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.view.Surface
import android.view.TextureView
import android.view.ViewGroup
import android.view.WindowManager

class CameraProbe(host: BirlinnActivity) : Probe(host, 1, Manifest.permission.CAMERA) {
    private val manager = host.getSystemService(CameraManager::class.java)
    private var dialog: AlertDialog? = null
    private var camera: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var surface: Surface? = null

    override fun availability() =
        if (manager?.cameraIdList?.isNotEmpty() == true) READY else ABSENT

    override fun open() {
        val preview = TextureView(host)
        val window = AlertDialog.Builder(host)
            .setView(preview)
            .setPositiveButton(android.R.string.ok, null)
            .create()
        window.window?.addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED)
        dialog = window
        window.setOnDismissListener { if (window === dialog) finish(READY) }
        preview.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
            override fun onSurfaceTextureAvailable(texture: SurfaceTexture, w: Int, h: Int) {
                if (dialog !== window) return
                try {
                    startPreview(texture)
                } catch (_: Exception) {
                    finish(UNAVAILABLE)
                }
            }
            override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
                if (dialog === window) finish(READY)
                return true
            }
            override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, w: Int, h: Int) {}
            override fun onSurfaceTextureUpdated(texture: SurfaceTexture) {}
        }
        window.show()
        preview.layoutParams = preview.layoutParams.apply {
            width = ViewGroup.LayoutParams.MATCH_PARENT
            height = (host.resources.displayMetrics.heightPixels * 0.55).toInt()
        }
    }

    @SuppressLint("MissingPermission")
    @Suppress("DEPRECATION")
    private fun startPreview(texture: SurfaceTexture) {
        val service = manager ?: return finish(ABSENT)
        val cameraId = service.cameraIdList.firstOrNull() ?: return finish(ABSENT)
        texture.setDefaultBufferSize(640, 480)
        val target = Surface(texture)
        surface = target
        service.openCamera(cameraId, host.mainExecutor, object : CameraDevice.StateCallback() {
            override fun onOpened(device: CameraDevice) {
                if (surface !== target) return device.close()
                camera = device
                try {
                    device.createCaptureSession(listOf(target), object : CameraCaptureSession.StateCallback() {
                        override fun onConfigured(active: CameraCaptureSession) {
                            if (surface !== target) return active.close()
                            session = active
                            try {
                                val request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW)
                                request.addTarget(target)
                                active.setRepeatingRequest(request.build(), null, null)
                            } catch (_: Exception) {
                                finish(UNAVAILABLE)
                            }
                        }
                        override fun onConfigureFailed(active: CameraCaptureSession) {
                            active.close()
                            if (surface === target) finish(UNAVAILABLE)
                        }
                    }, null)
                } catch (_: Exception) {
                    finish(UNAVAILABLE)
                }
            }

            override fun onDisconnected(device: CameraDevice) {
                device.close()
                if (surface === target) finish(UNAVAILABLE)
            }
            override fun onError(device: CameraDevice, error: Int) = onDisconnected(device)
        })
    }

    private fun finish(result: Int) {
        close()
        report(result)
    }

    override fun close() {
        val window = dialog
        dialog = null
        val target = surface
        surface = null
        session?.close()
        session = null
        camera?.close()
        camera = null
        target?.release()
        window?.dismiss()
    }
}
