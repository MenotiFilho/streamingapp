package dev.streamingapp.tv.client

/**
 * The oldest WebView that runs the client. Vite builds it for its
 * `baseline-widely-available` target, Chrome 111, and its sheets use
 * `color-mix()`, which Chrome has from 111 too. Raise it with either.
 */
const val OLDEST_WEBVIEW = 111

enum class ClientSupport { RUNS, TOO_OLD, NONE }

/** [userAgent] is the WebView's own; null where there is no WebView to ask. */
fun clientSupport(userAgent: String?): ClientSupport {
    if (userAgent == null) return ClientSupport.NONE
    val major = Regex("""Chrome/(\d+)\.""").find(userAgent)?.groupValues?.get(1)?.toIntOrNull()
    return if (major != null && major >= OLDEST_WEBVIEW) ClientSupport.RUNS else ClientSupport.TOO_OLD
}
