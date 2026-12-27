package dev.birlinn.host

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.net.http.SslCertificate
import android.net.http.SslError
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.WindowInsets
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.SslErrorHandler
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.TextView
import java.security.cert.CertificateFactory
import java.security.cert.X509Certificate

// A page over the app in a full-screen dialog. The first page and its redirects load in the
// view; every later link or redirect is cancelled and handed to the app (form posts are not:
// WebView never asks about them). The page can close the dialog with window.<bridge>.dismiss().
// A page the user or the page itself closed, or that went with its activity, is told; one the app
// closed or replaced is no longer `dialog` when it goes.
object BirlinnWeb {
    @JvmStatic external fun link(url: String)
    @JvmStatic external fun closed()

    private var dialog: Dialog? = null

    @SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
    fun show(host: Activity, url: String, bridge: String, closeLabel: String, trust: String) {
        close()
        // The app may ask from its own thread as the activity goes.
        if (host.isFinishing || host.isDestroyed) return
        val window = Dialog(host, android.R.style.Theme_Black_NoTitleBar)
        window.setOwnerActivity(host)
        val server = Uri.parse(url).host
        val web = WebView(host)
        var loaded = false
        web.settings.apply {
            javaScriptEnabled = true
            javaScriptCanOpenWindowsAutomatically = false
            mediaPlaybackRequiresUserGesture = true
            domStorageEnabled = false
            cacheMode = WebSettings.LOAD_NO_CACHE
            allowFileAccess = false
            allowContentAccess = false
        }
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false)
        web.addJavascriptInterface(object {
            @JavascriptInterface
            fun dismiss() {
                web.post { window.dismiss() }
            }
        }, bridge)
        web.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                if (!request.isForMainFrame) return false
                val scheme = request.url.scheme
                if (!loaded && (scheme == "https" || scheme == "http")) return false
                link(request.url.toString())
                return true
            }

            // What Android before 7 calls instead. It can't tell a frame's page from the main one.
            @Suppress("DEPRECATION")
            @Deprecated("Deprecated in Java")
            override fun shouldOverrideUrlLoading(view: WebView, url: String): Boolean {
                val scheme = Uri.parse(url).scheme
                if (!loaded && (scheme == "https" || scheme == "http")) return false
                link(url)
                return true
            }

            override fun onPageFinished(view: WebView, url: String) {
                loaded = true
            }

            override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
                val untrusted = error.primaryError == SslError.SSL_UNTRUSTED &&
                    !error.hasError(SslError.SSL_IDMISMATCH)
                val asked = server != null && server.equals(Uri.parse(error.url).host, ignoreCase = true)
                if (asked && untrusted && signed(error.certificate, trust)) {
                    handler.proceed()
                } else {
                    handler.cancel()
                }
            }
        }
        val density = host.resources.displayMetrics.density
        val size = (40 * density).toInt()
        val margin = (8 * density).toInt()
        val closer = TextView(host).apply {
            text = "\u00d7"
            textSize = 24f
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER
            contentDescription = closeLabel
            isClickable = true
            isFocusable = true
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
            accessibilityDelegate = object : View.AccessibilityDelegate() {
                override fun onInitializeAccessibilityNodeInfo(v: View, info: android.view.accessibility.AccessibilityNodeInfo) {
                    super.onInitializeAccessibilityNodeInfo(v, info)
                    info.className = android.widget.Button::class.java.name
                }
            }
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.argb(128, 0, 0, 0))
            }
            setOnClickListener { window.dismiss() }
        }
        val root = FrameLayout(host).apply {
            setBackgroundColor(Color.BLACK)
            addView(web, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            addView(closer, FrameLayout.LayoutParams(size, size, Gravity.TOP or Gravity.END).apply {
                setMargins(margin, margin, margin, margin)
            })
            setOnApplyWindowInsetsListener { view, insets ->
                if (Build.VERSION.SDK_INT >= 30) {
                    val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or WindowInsets.Type.ime())
                    view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                    WindowInsets.CONSUMED
                } else {
                    padBefore11(view, insets)
                }
            }
        }
        window.setContentView(root)
        // The activity window draws in software; a WebView needs hardware drawing.
        window.window?.addFlags(WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED)
        window.window?.setLayout(MATCH_PARENT, MATCH_PARENT)
        window.setOnDismissListener {
            if (dialog === window) {
                dialog = null
                closed()
            }
            web.clearCache(true)
            // WebView would let the server through for the rest of the process.
            web.clearSslPreferences()
            web.destroy()
        }
        dialog = window
        window.show()
        web.loadUrl(url)
    }

    @Suppress("DEPRECATION")
    private fun padBefore11(view: View, insets: WindowInsets): WindowInsets {
        view.setPadding(
            insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
            insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
        )
        return insets.consumeSystemWindowInsets()
    }

    // Before Android 10 the X.509 form is only in the certificate's saved state.
    private fun x509(certificate: SslCertificate): X509Certificate? {
        if (Build.VERSION.SDK_INT >= 29) return certificate.x509Certificate
        val bytes = SslCertificate.saveState(certificate)?.getByteArray("x509-certificate") ?: return null
        return CertificateFactory.getInstance("X.509").generateCertificate(bytes.inputStream()) as X509Certificate
    }

    // Whether the app's extra authority, a PEM certificate, signed this server certificate.
    private fun signed(certificate: SslCertificate, trust: String): Boolean {
        if (trust.isEmpty()) return false
        return try {
            val server = x509(certificate) ?: return false
            val authority = CertificateFactory.getInstance("X.509")
                .generateCertificate(trust.byteInputStream()) as X509Certificate
            server.checkValidity()
            server.verify(authority.publicKey)
            true
        } catch (_: Exception) {
            false
        }
    }

    // A window left open leaks its activity, and closing it later throws.
    fun gone(activity: Activity) {
        dialog?.let { if (it.ownerActivity === activity) it.dismiss() }
    }

    fun close() {
        val open = dialog ?: return
        dialog = null
        open.dismiss()
    }
}
