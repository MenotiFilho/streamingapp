package dev.streamingapp.tv.client

import java.net.URI
import java.net.URISyntaxException

/*
 * The client is served from the APK's own assets, under one https origin that
 * only the app's WebView answers (ADR-0058 §1).
 */

/** Reserved by Android for an app's own files; `src/window/tvLink.ts` knows it. */
private const val HOST = "appassets.androidplatform.net"
const val CLIENT_ORIGIN = "https://$HOST"
const val CLIENT_PAGE = "$CLIENT_ORIGIN/"

/** Only the APK's scripts, and artwork from wherever an Addon keeps it. */
const val CONTENT_POLICY =
    "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; " +
        "img-src 'self' data: blob: http: https:; connect-src 'self'; frame-src 'none'; object-src 'none'; " +
        "base-uri 'none'; form-action 'none'"

sealed interface Served {
    /** Not the app's origin: the WebView fetches it itself. */
    data object Network : Served

    /** The app's origin, and nothing of the client's: it never leaves the device. */
    data object Missing : Served

    /** [path] in the APK's assets. */
    data class Asset(val path: String, val mime: String) : Served
}

private val MIMES = mapOf(
    "html" to "text/html",
    "js" to "text/javascript",
    "css" to "text/css",
    "json" to "application/json",
    "svg" to "image/svg+xml",
    "png" to "image/png",
    "jpg" to "image/jpeg",
    "webp" to "image/webp",
    "woff2" to "font/woff2",
    "txt" to "text/plain",
)

/** No dot first, so no `..`, and nothing that was escaped or could be read as a separator. */
private val SEGMENT = Regex("""[A-Za-z0-9_\-][A-Za-z0-9_\-.]*""")

private fun parsed(url: String): URI? = try {
    URI(url)
} catch (_: URISyntaxException) {
    null
}

private fun URI.isOurs() = scheme == "https" && rawAuthority == HOST

fun served(url: String, method: String): Served {
    val at = parsed(url)
        ?: return if (url.startsWith("$CLIENT_ORIGIN/")) Served.Missing else Served.Network
    if (!at.isOurs()) return Served.Network
    if (method != "GET") return Served.Missing
    val path = at.rawPath.removePrefix("/").ifEmpty { "index.html" }
    if (!path.split('/').all(SEGMENT::matches)) return Served.Missing
    val mime = MIMES[path.substringAfterLast('.', "")] ?: return Served.Missing
    return Served.Asset("client/$path", mime)
}

/** Whether the page may go to [url]: to itself and nowhere else. */
fun staysHere(url: String): Boolean {
    val at = parsed(url) ?: return false
    return at.isOurs() && (at.rawPath == "/" || at.rawPath == "/index.html")
}
