package dev.streamingapp.tv.client

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ClientAssetsTest {
    private val origin = "https://appassets.androidplatform.net"

    private fun asset(path: String, mime: String) = Served.Asset("client/$path", mime)

    @Test
    fun `the client's own files come from the APK`() {
        assertEquals(asset("index.html", "text/html"), served("$origin/", "GET"))
        assertEquals(asset("assets/index-a1.js", "text/javascript"), served("$origin/assets/index-a1.js", "GET"))
        assertEquals(asset("assets/index-a1.css", "text/css"), served("$origin/assets/index-a1.css?v=1", "GET"))
        assertEquals(
            asset("fonts/figtree.woff2", "font/woff2"),
            served("$origin/fonts/figtree.woff2", "GET"),
        )
        assertEquals(asset("assets/tmdb.svg", "image/svg+xml"), served("$origin/assets/tmdb.svg", "GET"))
    }

    @Test
    fun `the app's origin never reaches the network, whatever is asked of it`() {
        for (path in listOf("/../secrets", "/assets/../../x.js", "/%2e%2e/x.js", "/a/%2Fetc.js", "/a\\b.js", "/x.bin")) {
            assertEquals(path, Served.Missing, served(origin + path, "GET"))
        }
        assertEquals(Served.Missing, served("$origin/index.html", "POST"))
    }

    @Test
    fun `everything else is the network's, artwork above all`() {
        for (url in listOf(
            "http://images.example/poster.jpg",
            "https://images.example/poster.jpg",
            "http://appassets.androidplatform.net/",
            "https://appassets.androidplatform.net.example/",
            "https://appassets.androidplatform.net@images.example/x.png",
        )) {
            assertEquals(url, Served.Network, served(url, "GET"))
        }
    }

    @Test
    fun `the page goes nowhere else`() {
        assertTrue(staysHere("$origin/"))
        assertTrue(staysHere("$origin/index.html"))
        assertFalse(staysHere("$origin/assets/index-a1.js"))
        assertFalse(staysHere("https://images.example/"))
        assertFalse(staysHere("file:///android_asset/client/index.html"))
        assertFalse(staysHere("intent://x"))
    }

    @Test
    fun `nothing but the app's own files may run`() {
        val policy = CONTENT_POLICY.split(';').map { it.trim() }
        assertTrue("default-src 'none'" in policy)
        assertTrue("script-src 'self'" in policy)
        assertTrue("frame-src 'none'" in policy)
    }
}
