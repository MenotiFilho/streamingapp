package dev.streamingapp.tv.controls

import java.util.Locale
import kotlin.math.roundToInt

/** As the window writes it (`src/core/playback.ts`). */
fun formatTime(seconds: Double?): String {
    if (seconds == null || !seconds.isFinite() || seconds < 0) return "--:--"
    val whole = seconds.toLong()
    val minutes = whole / 60
    val rest = (whole % 60).toString().padStart(2, '0')
    if (minutes < 60) return "$minutes:$rest"
    return "${minutes / 60}:${(minutes % 60).toString().padStart(2, '0')}:$rest"
}

/** A Track's two lines. */
data class TrackName(val title: String, val detail: String?)

/** The names of Tracks of one kind, in order; two that would read the same are told apart. */
fun trackNames(tracks: List<TvTrack>): List<TrackName> {
    val sourced = apart(tracks, tracks.map(::trackName)) {
        listOfNotNull(if (it.embedded) "In the file" else "External", it.codec)
    }
    return apart(tracks, sourced) { listOf("Track ${it.id}") }
}

private fun apart(
    tracks: List<TvTrack>,
    names: List<TrackName>,
    more: (TvTrack) -> List<String>,
): List<TrackName> {
    val seen = names.groupingBy { it }.eachCount()
    return names.mapIndexed { index, name ->
        if (seen.getValue(name) == 1) return@mapIndexed name
        name.copy(detail = (listOfNotNull(name.detail) + more(tracks[index])).joinToString(" · "))
    }
}

private val HEARING_IMPAIRED = Regex(
    """\bsdh\b|\bcc\b|closed captions?|hearing[ -]impaired|hard of hearing|[\[(]hi[\])]""",
    RegexOption.IGNORE_CASE,
)
private val FORCED = Regex("""\bforced\b""", RegexOption.IGNORE_CASE)
private val SAID_BY_MARKS = listOf("sdh", "cc", "hi", "hearing", "impaired", "forced", "subtitle", "subtitles")

/** The window's rule (`src/core/playerPanels.ts`): the language, who it is for, then its own title. */
private fun trackName(track: TvTrack): TrackName {
    val own = track.title?.trim()?.ifEmpty { null }
    val marks = listOfNotNull(
        "hearing impaired".takeIf { track.hearingImpaired || own?.contains(HEARING_IMPAIRED) == true },
        "forced".takeIf { track.forced || own?.contains(FORCED) == true },
    )
    val language = language(track.language)
        ?: return TrackName((listOf(own ?: "Track ${track.id}") + marks).joinToString(" · "), null)
    val title = (listOf(language.name) + marks).joinToString(" · ")
    val said = (listOf(title) + language.also + SAID_BY_MARKS).flatMap(::wordsOf).toSet()
    return TrackName(title, own?.takeUnless { said.containsAll(wordsOf(it)) })
}

private fun wordsOf(text: String) = text.lowercase().split(Regex("""[^\p{L}\p{N}]+""")).filter { it.isNotEmpty() }

private class Language(val name: String, val also: List<String>)

private val ALIASES = mapOf(
    "pob" to "pt-br", "es-mx" to "es-419", "zh-cn" to "zh-hans", "zh-sg" to "zh-hans", "chs" to "zh-hans",
    "zh-tw" to "zh-hant", "zh-hk" to "zh-hant", "cht" to "zh-hant", "nb" to "no", "nob" to "no", "nn" to "no",
    "nno" to "no",
)

/** The three-letter codes a container writes, the bibliographic ones too. */
private val THREE_LETTERS: Map<String, String> by lazy {
    Locale.getISOLanguages().associateBy { Locale.forLanguageTag(it).isO3Language } + mapOf(
        "fre" to "fr", "ger" to "de", "dut" to "nl", "cze" to "cs", "gre" to "el", "chi" to "zh",
        "per" to "fa", "rum" to "ro", "slo" to "sk", "ice" to "is", "may" to "ms", "alb" to "sq",
        "arm" to "hy", "baq" to "eu", "bur" to "my", "geo" to "ka", "mac" to "mk", "wel" to "cy",
    )
}

/** Null where the file named no one language. */
private fun language(tag: String?): Language? {
    val written = tag?.trim()?.replace('_', '-').orEmpty()
    val lower = written.lowercase()
    if (lower.isEmpty() || lower in setOf("und", "mul", "mis", "zxx")) return null
    val parts = (ALIASES[lower] ?: lower).split("-", limit = 2)
    val primary = THREE_LETTERS[parts[0]] ?: parts[0]
    val locale = Locale.forLanguageTag((listOf(primary) + parts.drop(1)).joinToString("-"))
    val name = locale.getDisplayName(locale).ifEmpty { return Language(written, emptyList()) }
    return Language(
        name.replaceFirstChar { it.titlecase(locale) },
        listOf(locale.getDisplayName(Locale.ENGLISH), written, parts[0]),
    )
}

/** The most the Host takes. */
private const val MOST_COVERED = 0.4

/** How much of the picture's bottom the bar covers, as `cover_picture` says it. */
fun coveredBottom(barTop: Int?, height: Int): Double {
    if (barTop == null || barTop <= 0 || height <= 0) return 0.0
    // Three places are under a pixel or two: a layout that trembles says nothing new.
    val covered = (maxOf(0, height - barTop) * 1000.0 / height).roundToInt() / 1000.0
    return minOf(MOST_COVERED, covered)
}
