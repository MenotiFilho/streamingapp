package dev.streamingapp.tv.controls

import org.json.JSONObject

/** One Action of the Host's, as the TV sends it. */
data class TvAction(val type: String, val args: Map<String, Any?> = emptyMap()) {
    fun envelope(): String =
        JSONObject().put("version", VERSION).put("action", json(args + ("type" to type))).toString()

    /** An episode step waits for Streams to be found, which takes seconds. */
    val opens: Boolean get() = type == "next_episode" || type == "previous_episode"

    private fun json(fields: Map<*, *>): JSONObject = JSONObject().apply {
        fields.forEach { (name, value) ->
            put(name as String, if (value is Map<*, *>) json(value) else value ?: JSONObject.NULL)
        }
    }

    companion object {
        private const val VERSION = 2

        fun setPaused(paused: Boolean) = TvAction("set_paused", mapOf("paused" to paused))

        fun seekTo(seconds: Double) = TvAction("seek", mapOf("target" to mapOf("kind" to "to", "seconds" to seconds)))

        fun audioTrack(id: Int) = TvAction("set_audio_track", mapOf("track" to id))

        fun subtitleTrack(id: Int?) = TvAction("set_subtitle_track", mapOf("track" to id))

        fun coverPicture(bottom: Double) = TvAction("cover_picture", mapOf("bottom" to bottom))

        val STOP = TvAction("stop_playback")
        val CANCEL_AUTOPLAY = TvAction("cancel_autoplay")
        val NEXT_EPISODE = TvAction("next_episode")
        val PREVIOUS_EPISODE = TvAction("previous_episode")
        val NEXT_CHAPTER = TvAction("next_chapter")
        val PREVIOUS_CHAPTER = TvAction("previous_chapter")
    }
}
