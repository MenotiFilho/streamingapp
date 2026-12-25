package dev.streamingapp.tv.player

import org.json.JSONArray
import org.json.JSONObject

data class Size(val width: Int, val height: Int)

/** What is known of the player, about one open. */
data class Report(
    val open: Long,
    val state: PlayState,
    val position: Double? = null,
    val duration: Double? = null,
    val bufferedEnd: Double? = null,
    val stalled: Boolean = false,
    val failure: String? = null,
    /** Null until Media3 has said them. */
    val tracks: List<HostTrack>? = null,
    val chapters: List<ChapterMark> = emptyList(),
    val chapter: Int? = null,
    val speed: Double = 1.0,
    val sound: Sound = Sound(),
    val subtitleDelay: Double = 0.0,
    val crop: Rectangle? = null,
    val aspect: Double? = null,
    val resolution: Size? = null,
    val bitrate: Long? = null,
    val droppedFrames: Long? = null,
    val decoder: String? = null,
) {
    fun toJson(): String = json(
        "open" to open,
        "state" to state.name.lowercase(),
        "position" to position,
        "duration" to duration,
        "buffered" to bufferedEnd?.let { json("start" to (position ?: 0.0), "end" to it) },
        "stalled" to stalled,
        "failure" to failure,
        "tracks" to tracks?.let { list -> JSONArray(list.map(::track)) },
        "chapters" to JSONArray(
            chapters.mapIndexed { index, it -> json("index" to index, "title" to it.title, "time" to it.time) },
        ),
        "chapter" to chapter,
        "speed" to speed,
        "volume" to sound.level,
        "muted" to sound.muted,
        "subtitleDelay" to subtitleDelay,
        "crop" to crop?.let { json("width" to it.width, "height" to it.height, "x" to it.x, "y" to it.y) },
        "aspect" to aspect,
        "resolution" to resolution?.let { json("width" to it.width, "height" to it.height) },
        "statistics" to json(
            "bitrate" to bitrate,
            "droppedFrames" to droppedFrames,
            "hardwareDecode" to decoder,
        ),
    ).toString()
}

private fun track(told: HostTrack): JSONObject = told.track.let {
    json(
        "id" to told.id,
        "kind" to it.kind.name.lowercase(),
        "language" to it.language,
        "title" to it.title,
        "codec" to it.codec,
        "embedded" to it.embedded,
        "selected" to it.selected,
        "default" to it.default,
        "forced" to it.forced,
        "hearingImpaired" to it.hearingImpaired,
    )
}

/** A field with nothing to say is left out, which the contract reads as null. */
private fun json(vararg fields: Pair<String, Any?>): JSONObject = JSONObject().apply {
    fields.forEach { (name, value) -> if (value != null) put(name, value) }
}
