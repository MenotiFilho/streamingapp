package dev.streamingapp.tv.client

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.view.inputmethod.InputMethodManager
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebMessage
import android.webkit.WebMessagePort
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import dev.streamingapp.tv.BuildConfig
import java.io.ByteArrayInputStream
import java.io.IOException

/**
 * The WebView holding the window's client, over the video: the APK's own files,
 * and a message port that only that page is handed. It is seen through where
 * the client paints nothing.
 */
@SuppressLint("ViewConstructor", "SetJavaScriptEnabled")
class ClientView(context: Context, private val events: Events) : WebView(context) {
    interface Events {
        fun asked(request: PageRequest)

        /** The renderer died: this view is of no more use. */
        fun rendererGone()
    }

    private var port: WebMessagePort? = null

    /** Whether the client has asked for anything yet, and so takes keys. */
    var ready = false
        private set

    init {
        if (BuildConfig.DEBUG) setWebContentsDebuggingEnabled(true)
        setBackgroundColor(Color.TRANSPARENT)
        isFocusable = true
        isFocusableInTouchMode = true
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) defaultFocusHighlightEnabled = false
        with(settings) {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            @Suppress("DEPRECATION")
            allowFileAccessFromFileURLs = false
            @Suppress("DEPRECATION")
            allowUniversalAccessFromFileURLs = false
            // Artwork alone may be plain HTTP: the content policy holds the rest.
            mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
            setGeolocationEnabled(false)
            useWideViewPort = true
            // The client sizes itself to the screen.
            textZoom = 100
        }
        webViewClient = Page()
        webChromeClient = object : WebChromeClient() {
            // Android's log is not for what may name a Stream's or an Addon's address.
            override fun onConsoleMessage(message: ConsoleMessage) = !BuildConfig.DEBUG
        }
        loadUrl(CLIENT_PAGE)
    }

    /** One message to the client; dropped before it has its port. */
    fun tell(message: String) {
        port?.postMessage(WebMessage(message))
    }

    /** Android's keyboard, for the field the page has focused. */
    fun showKeyboard() {
        requestFocus()
        context.getSystemService(InputMethodManager::class.java).showSoftInput(this, 0)
    }

    /** What the engine holds in memory and can fetch again; the disk's copy stays. */
    fun giveMemoryBack() = clearCache(false)

    /** Takes the view off the screen and lets the engine go. */
    fun close() {
        hangUp()
        (parent as? ViewGroup)?.removeView(this)
        destroy()
    }

    private fun hangUp() {
        port?.close()
        port = null
        ready = false
    }

    private fun handOver() {
        val (ours, theirs) = createWebMessageChannel()
        ours.setWebMessageCallback(object : WebMessagePort.WebMessageCallback() {
            override fun onMessage(from: WebMessagePort, message: WebMessage) {
                // A message already on its way when the port was closed.
                if (from !== port) return
                val request = message.data?.let(::pageRequest) ?: return
                ready = true
                events.asked(request)
            }
        })
        port = ours
        // To the main frame, and only while it is the app's own origin.
        postWebMessage(WebMessage(PORT_MESSAGE, arrayOf(theirs)), Uri.parse(CLIENT_ORIGIN))
    }

    private inner class Page : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) =
            !staysHere(request.url.toString())

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
            when (val found = served(request.url.toString(), request.method)) {
                Served.Network -> null
                Served.Missing -> missing()
                is Served.Asset -> try {
                    val headers = mapOf(
                        "Content-Security-Policy" to CONTENT_POLICY,
                        "X-Content-Type-Options" to "nosniff",
                    )
                    WebResourceResponse(found.mime, "utf-8", 200, "OK", headers, context.assets.open(found.path))
                } catch (_: IOException) {
                    missing()
                }
            }

        // The client's script has run by now, and listens for the port.
        override fun onPageFinished(view: WebView, url: String) {
            if (port == null && staysHere(url)) handOver()
        }

        override fun onPageStarted(view: WebView, url: String, favicon: android.graphics.Bitmap?) = hangUp()

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            events.rendererGone()
            return true
        }
    }

    private fun missing() =
        WebResourceResponse("text/plain", "utf-8", 404, "Not Found", emptyMap(), ByteArrayInputStream(ByteArray(0)))
}
