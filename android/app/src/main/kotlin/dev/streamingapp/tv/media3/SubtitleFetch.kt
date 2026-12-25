package dev.streamingapp.tv.media3

import android.net.Uri
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.text.Cue
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.extractor.text.SubtitleParser
import androidx.media3.extractor.text.ssa.SsaParser
import androidx.media3.extractor.text.subrip.SubripParser
import androidx.media3.extractor.text.webvtt.WebvttParser
import dev.streamingapp.tv.player.Fetch
import dev.streamingapp.tv.player.ReadSubtitle
import dev.streamingapp.tv.player.SubtitleKind
import dev.streamingapp.tv.player.Timed
import dev.streamingapp.tv.player.Timeline
import dev.streamingapp.tv.player.decodeSubtitle
import dev.streamingapp.tv.player.readUpTo
import dev.streamingapp.tv.player.subtitleKind
import dev.streamingapp.tv.player.unpack

/**
 * Fetches an Addon's subtitle file and reads its lines. Blocks. Null for what
 * cannot be had, and nothing is logged: an exception here names the address.
 */
@OptIn(UnstableApi::class)
internal fun fetchSubtitle(fetch: Fetch, cancelled: () -> Boolean): ReadSubtitle<Cue>? = try {
    download(fetch.url, cancelled)?.let { bytes -> parse(bytes, fetch.language) }
} catch (_: Exception) {
    null
} catch (_: OutOfMemoryError) {
    null
}

@OptIn(UnstableApi::class)
private fun download(url: String, cancelled: () -> Boolean): ByteArray? {
    val source = DefaultHttpDataSource.Factory().setAllowCrossProtocolRedirects(true).createDataSource()
    val deadline = SystemClock.elapsedRealtime() + PATIENCE_MS
    try {
        source.open(DataSpec(Uri.parse(url)))
        return readUpTo(
            { part -> source.read(part, 0, part.size).let { if (it == C.RESULT_END_OF_INPUT) -1 else it } },
            MOST_BYTES,
        ) { cancelled() || SystemClock.elapsedRealtime() > deadline }
    } finally {
        source.close()
    }
}

@OptIn(UnstableApi::class)
private fun parse(bytes: ByteArray, language: String?): ReadSubtitle<Cue>? {
    val text = decodeSubtitle(unpack(bytes, MOST_BYTES) ?: return null, language)
    val kind = subtitleKind(text) ?: return null
    val parser: SubtitleParser = when (kind) {
        SubtitleKind.SRT -> SubripParser()
        SubtitleKind.VTT -> WebvttParser()
        SubtitleKind.SSA -> SsaParser()
    }
    val lines = ArrayList<Timed<Cue>>()
    parser.parse(text.toByteArray(), SubtitleParser.OutputOptions.allCues()) { entry ->
        val end = if (entry.durationUs == C.TIME_UNSET) entry.startTimeUs + UNTIMED_US else entry.endTimeUs
        for (cue in entry.cues) {
            if (lines.size < MOST_LINES) lines.add(Timed(entry.startTimeUs, end, cue))
        }
    }
    return if (lines.isEmpty()) null else ReadSubtitle(kind, Timeline(lines))
}

// What a 1 GB stick can take: a long film's ASS with its styling is a few MB.
private const val MOST_BYTES = 6 * 1024 * 1024
private const val MOST_LINES = 30_000
private const val PATIENCE_MS = 30_000L
private const val UNTIMED_US = 5_000_000L
