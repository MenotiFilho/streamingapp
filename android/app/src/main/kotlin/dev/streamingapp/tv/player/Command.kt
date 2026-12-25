package dev.streamingapp.tv.player

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** One command of the Host's to its Player. */
sealed interface Command {
    data class Open(val open: Long, val url: String, val start: Double?) : Command {
        // A Stream's address is in no log, so not in what a crash would print either.
        override fun toString() = "Open(open=$open, start=$start)"
    }

    data class Stop(val open: Long) : Command

    data class Pause(val on: Boolean) : Command

    data class SeekTo(val seconds: Double) : Command

    data class SeekBy(val seconds: Double) : Command

    data class AudioTrack(val id: Int) : Command

    /** A null [id] turns subtitles off. */
    data class SubtitleTrack(val id: Int?) : Command

    data class SubtitleDelay(val seconds: Double) : Command

    data class Speed(val rate: Double) : Command

    data class Volume(val level: Double) : Command

    data class Muted(val on: Boolean) : Command

    data class Chapter(val to: ChapterStep) : Command

    data class Crop(val rectangle: Rectangle?) : Command

    /** A null [ratio] is the Stream's own shape. */
    data class Aspect(val ratio: Double?) : Command

    data class SubtitleLanguages(val languages: List<String>) : Command

    data class AudioLanguages(val languages: List<String>) : Command

    data class StreamBuffer(val megabytes: Int?, val seconds: Int?) : Command

    /** `#RRGGBB`. */
    data class SubtitleColor(val color: String) : Command

    data class SubtitleScale(val scale: Double) : Command

    /** How much of the picture's bottom is covered, as a share of it. */
    data class PictureCovered(val bottom: Double) : Command

    /** An Addon's subtitle file, to join the open Stream. */
    data class AddSubtitle(val url: String, val title: String?, val language: String?) : Command {
        override fun toString() = "AddSubtitle(title=$title, language=$language)"
    }
}

/** Null for a command this Player does not know or cannot read. */
fun parseCommand(json: String): Command? = try {
    read(JSONObject(json))
} catch (_: JSONException) {
    // Not logged: the exception quotes the command, address and all.
    null
}

private fun read(command: JSONObject): Command? = when (command.getString("do")) {
    "open" -> Command.Open(command.getLong("open"), command.getString("url"), command.doubleOrNull("start"))
    "stop" -> Command.Stop(command.getLong("open"))
    "pause" -> Command.Pause(command.getBoolean("on"))
    "seek_to" -> Command.SeekTo(command.getDouble("seconds"))
    "seek_by" -> Command.SeekBy(command.getDouble("seconds"))
    "audio_track" -> Command.AudioTrack(command.getInt("id"))
    "subtitle_track" -> Command.SubtitleTrack(command.intOrNull("id"))
    "subtitle_delay" -> Command.SubtitleDelay(command.getDouble("seconds"))
    "speed" -> Command.Speed(command.getDouble("rate"))
    "volume" -> Command.Volume(command.getDouble("level"))
    "muted" -> Command.Muted(command.getBoolean("on"))
    "chapter" -> chapterStep(command.getJSONObject("to"))?.let(Command::Chapter)
    "crop" -> Command.Crop(
        command.optJSONObject("rectangle")?.let {
            Rectangle(it.getInt("width"), it.getInt("height"), it.getInt("x"), it.getInt("y"))
        },
    )
    "aspect" -> Command.Aspect(command.doubleOrNull("ratio"))
    "subtitle_languages" -> Command.SubtitleLanguages(command.getJSONArray("languages").strings())
    "audio_languages" -> Command.AudioLanguages(command.getJSONArray("languages").strings())
    "stream_buffer" -> Command.StreamBuffer(command.intOrNull("megabytes"), command.intOrNull("seconds"))
    "subtitle_color" -> Command.SubtitleColor(command.getString("color"))
    "subtitle_scale" -> Command.SubtitleScale(command.getDouble("scale"))
    "picture_covered" -> Command.PictureCovered(command.getDouble("bottom"))
    "add_subtitle" -> Command.AddSubtitle(
        command.getString("url"),
        command.stringOrNull("title"),
        command.stringOrNull("language"),
    )
    else -> null
}

private fun chapterStep(to: JSONObject): ChapterStep? = when (to.getString("kind")) {
    "next" -> ChapterStep.Next
    "previous" -> ChapterStep.Previous
    "at" -> ChapterStep.At(to.getInt("index"))
    else -> null
}

private fun JSONObject.doubleOrNull(name: String) = if (isNull(name)) null else getDouble(name)

private fun JSONObject.stringOrNull(name: String) = if (isNull(name)) null else getString(name)

private fun JSONObject.intOrNull(name: String) = if (isNull(name)) null else getInt(name)

private fun JSONArray.strings() = List(length()) { getString(it) }
