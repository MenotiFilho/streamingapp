package dev.streamingapp.tv.controls

import dev.streamingapp.tv.player.PlayState
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** What the Player last reported: cheap, and enough to know when to look. */
data class Signal(
    val open: Long,
    val state: PlayState,
    val position: Double? = null,
    val duration: Double? = null,
    val bufferedEnd: Double? = null,
    val stalled: Boolean = false,
)

fun signal(report: String): Signal? = try {
    val json = JSONObject(report)
    Signal(
        open = json.getLong("open"),
        state = state(json.getString("state")),
        position = json.number("position"),
        duration = json.number("duration"),
        bufferedEnd = json.optJSONObject("buffered")?.number("end"),
        stalled = json.optBoolean("stalled"),
    )
} catch (_: JSONException) {
    null
}

data class TvTrack(
    val id: Int,
    val subtitle: Boolean,
    val language: String? = null,
    val title: String? = null,
    val codec: String? = null,
    val embedded: Boolean = true,
    val selected: Boolean = false,
    val forced: Boolean = false,
    val hearingImpaired: Boolean = false,
)

sealed interface Autoplay {
    /** [episode] is `S1 E4`, with the episode's name where there is one. */
    data class Countdown(val episode: String, val remaining: Double, val duration: Double) : Autoplay

    data class StillWatching(val episode: String) : Autoplay

    data class NoStream(val detail: String) : Autoplay
}

/** What the TV reads out of a Snapshot. */
data class Playing(
    val state: PlayState = PlayState.IDLE,
    val failure: String? = null,
    val title: String = "",
    val subtitle: String? = null,
    val episode: Boolean = false,
    val chapters: Boolean = false,
    val position: Double? = null,
    val duration: Double? = null,
    val bufferedEnd: Double? = null,
    val tracks: List<TvTrack> = emptyList(),
    val autoplay: Autoplay? = null,
) {
    // Named here, where a Snapshot is read, and not on the screen's thread as the
    // panel opens: a stick takes long to find its first languages' names.
    val audio = tracks.offered(subtitle = false)
    val audioNames = trackNames(audio)
    val subtitles = tracks.offered(subtitle = true)
    val subtitleNames = trackNames(subtitles)
}

/** The file's own first. */
private fun List<TvTrack>.offered(subtitle: Boolean) = filter { it.subtitle == subtitle }.sortedBy { !it.embedded }

/** Null before the Host has a Snapshot. */
fun playing(snapshot: String): Playing? = try {
    read(JSONObject(snapshot))
} catch (_: JSONException) {
    null
}

private fun read(snapshot: JSONObject): Playing {
    val playback = snapshot.getJSONObject("playback")
    val now = playback.optJSONObject("nowPlaying")
    val video = now?.optJSONObject("video")?.word("id")
    val progress = snapshot.optJSONArray("watchProgress").objects()
        .firstOrNull { video != null && it.optJSONObject("video")?.word("id") == video }
    val episode = playback.optJSONObject("episode")
    return Playing(
        state = state(playback.getString("state")),
        failure = playback.word("failure"),
        title = progress?.optJSONObject("title")?.word("name")
            ?: now?.word("filename") ?: now?.word("name") ?: "",
        subtitle = episode?.let { episodeWords(it, progress?.optJSONObject("video")?.word("name")) },
        episode = episode != null,
        chapters = playback.optJSONArray("chapters").objects().isNotEmpty(),
        position = playback.number("position"),
        duration = playback.number("duration"),
        bufferedEnd = playback.optJSONObject("buffered")?.number("end"),
        tracks = playback.optJSONArray("tracks").objects().map(::track),
        autoplay = playback.optJSONObject("autoplay")?.let(::autoplay),
    )
}

private fun state(word: String) =
    PlayState.entries.firstOrNull { it.name.equals(word, ignoreCase = true) } ?: PlayState.IDLE

private fun track(track: JSONObject) = TvTrack(
    id = track.getInt("id"),
    subtitle = track.getString("kind") == "subtitle",
    language = track.word("language"),
    title = track.word("title"),
    codec = track.word("codec"),
    embedded = track.optBoolean("embedded", true),
    selected = track.optBoolean("selected"),
    forced = track.optBoolean("forced"),
    hearingImpaired = track.optBoolean("hearingImpaired"),
)

private fun autoplay(autoplay: JSONObject): Autoplay? {
    val next = autoplay.getJSONObject("next")
    val words = episodeWords(next.getJSONObject("episode"), next.word("name"))
    return when (autoplay.getString("phase")) {
        "countdown" -> Autoplay.Countdown(words, autoplay.getDouble("remaining"), autoplay.getDouble("duration"))
        "unattended_limit" -> Autoplay.StillWatching(words)
        "no_stream" -> Autoplay.NoStream(autoplay.word("detail").orEmpty())
        else -> null
    }
}

private fun episodeWords(episode: JSONObject, name: String?): String =
    listOfNotNull("S${episode.getInt("season")} E${episode.getInt("episode")}", name).joinToString(" · ")

private fun JSONObject.word(name: String) = if (isNull(name)) null else getString(name).ifBlank { null }

private fun JSONObject.number(name: String) = if (isNull(name)) null else getDouble(name)

private fun JSONArray?.objects() = if (this == null) emptyList() else List(length(), ::getJSONObject)
