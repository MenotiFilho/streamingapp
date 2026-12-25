package dev.streamingapp.tv.player

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.Charset
import java.util.zip.GZIPInputStream

enum class SubtitleKind(val codec: String) { SRT("subrip"), VTT("webvtt"), SSA("ass") }

/**
 * The file's kind, from its own words: servers send no content type or a wrong
 * one. Null for what is not a subtitle, an error page too.
 */
fun subtitleKind(text: String): SubtitleKind? {
    val head = text.take(HEAD).trimStart()
    return when {
        head.startsWith("WEBVTT") -> SubtitleKind.VTT
        SSA_SECTION.containsMatchIn(head) -> SubtitleKind.SSA
        SRT_TIMING.containsMatchIn(head) -> SubtitleKind.SRT
        else -> null
    }
}

/** The bytes, out of gzip if that is what they are; null above [max] or broken. */
fun unpack(bytes: ByteArray, max: Int): ByteArray? {
    val gzipped = bytes.size > 2 && bytes[0] == 0x1f.toByte() && bytes[1] == 0x8b.toByte()
    if (!gzipped) return bytes.takeIf { it.size <= max }
    return try {
        GZIPInputStream(ByteArrayInputStream(bytes)).use { readUpTo(it::read, max) }
    } catch (_: IOException) {
        null
    }
}

/** All that [read] gives, or null above [max] or once [stop] says to. */
fun readUpTo(read: (ByteArray) -> Int, max: Int, stop: () -> Boolean = { false }): ByteArray? {
    val out = ByteArrayOutputStream()
    val part = ByteArray(16 * 1024)
    while (!stop()) {
        val count = read(part)
        if (count < 0) return out.toByteArray()
        if (out.size() + count > max) return null
        out.write(part, 0, count)
    }
    return null
}

/**
 * A mark says which Unicode it is; without one, UTF-8, and what is not UTF-8 is
 * in the code page its [language] is written in.
 */
fun decodeSubtitle(bytes: ByteArray, language: String?): String {
    fun starts(vararg mark: Int) =
        bytes.size >= mark.size && mark.indices.all { bytes[it] == mark[it].toByte() }
    fun after(mark: Int, charset: Charset) = String(bytes, mark, bytes.size - mark, charset)

    return when {
        starts(0xef, 0xbb, 0xbf) -> after(3, Charsets.UTF_8)
        starts(0xff, 0xfe) -> after(2, Charsets.UTF_16LE)
        starts(0xfe, 0xff) -> after(2, Charsets.UTF_16BE)
        else -> strictUtf8(bytes)
            ?: mostlyUtf8(bytes)
            ?: String(bytes, Charset.forName(codePage(language)))
    }
}

private fun strictUtf8(bytes: ByteArray): String? = try {
    Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString()
} catch (_: CharacterCodingException) {
    null
}

/** A few broken bytes in a UTF-8 file: more of it reads than does not. */
private fun mostlyUtf8(bytes: ByteArray): String? {
    val text = String(bytes, Charsets.UTF_8)
    var broken = 0
    var read = 0
    for (char in text) {
        if (char == '\uFFFD') broken++ else if (char.code > 127) read++
    }
    return text.takeIf { read > broken }
}

private fun codePage(language: String?): String {
    val tag = language.orEmpty().lowercase()
    return when (tag.substringBefore('-')) {
        "pl", "pol", "cs", "cze", "ces", "sk", "slo", "slk", "hu", "hun", "ro", "rum", "ron",
        "hr", "hrv", "sl", "slv", "bs", "bos", "sq", "alb", "sqi",
        -> "windows-1250"
        "ru", "rus", "uk", "ukr", "bg", "bul", "sr", "srp", "mk", "mac", "mkd", "be", "bel" -> "windows-1251"
        "el", "ell", "gre" -> "windows-1253"
        "tr", "tur" -> "windows-1254"
        "he", "heb", "iw" -> "windows-1255"
        "ar", "ara", "fa", "per", "fas" -> "windows-1256"
        "et", "est", "lv", "lav", "lt", "lit" -> "windows-1257"
        "vi", "vie" -> "windows-1258"
        "th", "tha" -> "TIS-620"
        "ja", "jpn" -> "Shift_JIS"
        "ko", "kor" -> "EUC-KR"
        "zh", "chi", "zho", "chs", "zht" ->
            if (tag.contains("hant") || tag.endsWith("-tw") || tag.endsWith("-hk") || tag == "zht") "Big5" else "GB18030"
        else -> "windows-1252"
    }
}

private const val HEAD = 8 * 1024
private val SSA_SECTION = Regex("""(?m)^\[(Script Info|V4\+? Styles|Events)]""")
private val SRT_TIMING = Regex("""\d{1,2}:\d{2}:\d{2}[,.]\d{1,3}\s*-->""")
