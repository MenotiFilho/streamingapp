package dev.streamingapp.tv.player

import java.io.ByteArrayOutputStream
import java.util.zip.GZIPOutputStream
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SubtitleFileTest {
    private val srt = "1\r\n00:00:01,000 --> 00:00:02,000\r\nação\r\n"

    private fun gzip(bytes: ByteArray) = ByteArrayOutputStream().also { out ->
        GZIPOutputStream(out).use { it.write(bytes) }
    }.toByteArray()

    @Test
    fun `the kind is read from the words, not from what a server calls them`() {
        assertEquals(SubtitleKind.SRT, subtitleKind(srt))
        assertEquals(SubtitleKind.VTT, subtitleKind("WEBVTT\n\n00:01.000 --> 00:02.000\nhi\n"))
        assertEquals(SubtitleKind.SSA, subtitleKind("[Script Info]\nTitle: x\n[Events]\n"))
        assertEquals(SubtitleKind.SSA, subtitleKind("; by hand\n\n[V4+ Styles]\n"))
        assertNull(subtitleKind("<html><body>Not found</body></html>"))
        assertNull(subtitleKind(""))
    }

    @Test
    fun `a gzipped file is opened, and one that is not is left as it is`() {
        val bytes = srt.toByteArray()
        assertArrayEquals(bytes, unpack(gzip(bytes), 1_000))
        assertArrayEquals(bytes, unpack(bytes, 1_000))
    }

    @Test
    fun `a file above the size is refused, packed or not`() {
        assertNull(unpack(ByteArray(11), 10))
        assertNull(unpack(gzip(ByteArray(1_000)), 100))
        assertNull(unpack(byteArrayOf(0x1f, 0x8b.toByte(), 1, 2), 100))
    }

    @Test
    fun `UTF-8 and UTF-16 are read, with or without their mark`() {
        assertEquals("ação", decodeSubtitle("ação".toByteArray(), "pob"))
        assertEquals("ação", decodeSubtitle(byteArrayOf(-17, -69, -65) + "ação".toByteArray(), null))
        assertEquals("ação", decodeSubtitle(byteArrayOf(-1, -2) + "ação".toByteArray(Charsets.UTF_16LE), null))
        assertEquals("ação", decodeSubtitle(byteArrayOf(-2, -1) + "ação".toByteArray(Charsets.UTF_16BE), null))
    }

    @Test
    fun `what is not UTF-8 is read in its language's code page`() {
        fun read(text: String, charset: String, language: String?) =
            decodeSubtitle(text.toByteArray(charset(charset)), language)

        assertEquals("ação", read("ação", "windows-1252", "pob"))
        assertEquals("ação", read("ação", "windows-1252", null))
        assertEquals("żółć", read("żółć", "windows-1250", "pol"))
        assertEquals("привет", read("привет", "windows-1251", "ru"))
        assertEquals("γεια", read("γεια", "windows-1253", "ell"))
        assertEquals("şimdi", read("şimdi", "windows-1254", "tr"))
    }

    @Test
    fun `one broken byte in a UTF-8 file does not turn it into another code page`() {
        val bytes = "ação não é".toByteArray() + byteArrayOf(-23)
        assertEquals("ação não é\uFFFD", decodeSubtitle(bytes, "pt"))
    }
}
