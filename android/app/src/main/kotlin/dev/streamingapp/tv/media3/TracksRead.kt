package dev.streamingapp.tv.media3

import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.extractor.metadata.Chapter
import dev.streamingapp.tv.player.ChapterMark
import dev.streamingapp.tv.player.PlayerTrack
import dev.streamingapp.tv.player.TrackKind
import dev.streamingapp.tv.player.TrackRef
import dev.streamingapp.tv.player.VideoChoice
import dev.streamingapp.tv.player.orderedChapters

/** Media3's Tracks, in the words the rules take. */
@OptIn(UnstableApi::class)
internal fun playerTracks(tracks: Tracks): List<PlayerTrack> = tracks.groups.flatMap { group ->
    val kind = when (group.type) {
        C.TRACK_TYPE_AUDIO -> TrackKind.AUDIO
        C.TRACK_TYPE_TEXT -> TrackKind.SUBTITLE
        else -> return@flatMap emptyList()
    }
    List(group.length) { index ->
        val format = group.getTrackFormat(index)
        PlayerTrack(
            ref = TrackRef(group.mediaTrackGroup.id, index),
            kind = kind,
            decodable = group.isTrackSupported(index),
            language = format.language,
            title = format.label,
            // A subtitle's own codec: Media3 rewrites its MIME type while reading.
            codec = format.codecs ?: format.sampleMimeType,
            selected = group.isTrackSelected(index),
            default = format.selectionFlags and C.SELECTION_FLAG_DEFAULT != 0,
            forced = format.selectionFlags and C.SELECTION_FLAG_FORCED != 0,
            hearingImpaired = format.roleFlags and C.ROLE_FLAG_DESCRIBES_MUSIC_AND_SOUND != 0,
        )
    }
}

internal fun videoChoices(tracks: Tracks): List<VideoChoice> = tracks.groups
    .filter { it.type == C.TRACK_TYPE_VIDEO }
    .flatMap { group ->
        List(group.length) { index ->
            val format = group.getTrackFormat(index)
            VideoChoice(format.width, format.height, format.sampleMimeType, group.isTrackSupported(index))
        }
    }

/** Media3 hangs a file's chapters on its Tracks' metadata. */
@OptIn(UnstableApi::class)
internal fun chapterMarks(tracks: Tracks): List<ChapterMark> {
    val marks = mutableListOf<ChapterMark>()
    for (group in tracks.groups) {
        for (index in 0..<group.length) {
            val metadata = group.getTrackFormat(index).metadata ?: continue
            for (entry in 0..<metadata.length()) {
                val chapter = metadata[entry] as? Chapter ?: continue
                if (chapter.isHidden || chapter.startTimeMs < 0) continue
                marks += ChapterMark(chapter.startTimeMs / 1000.0, chapter.title?.value)
            }
        }
    }
    return orderedChapters(marks)
}
