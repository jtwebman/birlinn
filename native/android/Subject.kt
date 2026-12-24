package dev.birlinn.host

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Build
import com.google.android.gms.common.moduleinstall.ModuleInstall
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.common.MlKitException
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.segmentation.subject.SubjectSegmentation
import com.google.mlkit.vision.segmentation.subject.SubjectSegmenterOptions
import java.io.ByteArrayOutputStream
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit

object BirlinnSubject {
    @JvmStatic external fun bind()

    private const val ISOLATED: Byte = 0
    private const val NO_SUBJECT: Byte = 1
    private const val PREPARING: Byte = 2
    private const val FAILED: Byte = 3
    private const val UNAVAILABLE: Byte = 4

    private lateinit var app: Context

    // Constructing the client runs the module's native init, so not at launch.
    private val segmenter by lazy {
        SubjectSegmentation.getClient(
            SubjectSegmenterOptions.Builder().enableForegroundConfidenceMask().build(),
        )
    }

    // The module's native code dies with SIGILL on an arm64 emulator, past any catch.
    private val emulator: Boolean by lazy {
        Build.FINGERPRINT.contains("generic") ||
            Build.FINGERPRINT.startsWith("unknown") ||
            Build.MODEL.contains("google_sdk") ||
            Build.MODEL.contains("Emulator") ||
            Build.MODEL.contains("Android SDK built for") ||
            Build.HARDWARE.contains("goldfish") ||
            Build.HARDWARE.contains("ranchu") ||
            Build.PRODUCT.contains("sdk_gphone") ||
            Build.PRODUCT.contains("google_sdk")
    }

    fun init(context: Context) {
        app = context.applicationContext
        bind()
    }

    @JvmStatic
    fun available(): Boolean {
        if (emulator) return false
        return try {
            val modules = ModuleInstall.getClient(app)
            val ready = Tasks.await(modules.areModulesAvailable(segmenter), 30, TimeUnit.SECONDS).areModulesAvailable()
            if (!ready) modules.deferredInstall(segmenter)
            ready
        } catch (_: Exception) {
            false
        }
    }

    @JvmStatic
    fun isolate(encoded: ByteArray): ByteArray {
        if (emulator) return byteArrayOf(UNAVAILABLE)
        val bitmap = BitmapFactory.decodeByteArray(encoded, 0, encoded.size) ?: return byteArrayOf(FAILED)
        try {
            val result = try {
                Tasks.await(segmenter.process(InputImage.fromBitmap(bitmap, 0)), 30, TimeUnit.SECONDS)
            } catch (e: ExecutionException) {
                val cause = e.cause
                val waiting = cause is MlKitException &&
                    cause.message?.contains("Waiting for the subject segmentation optional module", ignoreCase = true) == true
                return byteArrayOf(if (waiting) PREPARING else FAILED)
            } catch (_: Exception) {
                return byteArrayOf(FAILED)
            }
            val mask = result.foregroundConfidenceMask ?: return byteArrayOf(NO_SUBJECT)
            val width = bitmap.width
            val height = bitmap.height
            val pixels = IntArray(width * height)
            bitmap.getPixels(pixels, 0, width, 0, 0, width, height)
            val confidences = FloatArray(width * height)
            mask.rewind()
            mask.get(confidences)
            for (i in pixels.indices) {
                val alpha = ((pixels[i] ushr 24) * confidences[i].coerceIn(0f, 1f)).toInt().coerceIn(0, 255)
                pixels[i] = (alpha shl 24) or (pixels[i] and 0x00FFFFFF)
            }
            val cut = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            cut.setPixels(pixels, 0, width, 0, 0, width, height)
            val png = ByteArrayOutputStream()
            png.write(ISOLATED.toInt())
            cut.compress(Bitmap.CompressFormat.PNG, 100, png)
            cut.recycle()
            return png.toByteArray()
        } finally {
            bitmap.recycle()
        }
    }
}
