package dev.streamingapp.tv.media3

import android.content.Context
import android.os.Looper
import android.os.SystemClock
import android.view.Surface
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.Cue
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.DecoderReuseEvaluation
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.analytics.AnalyticsListener
import dev.streamingapp.tv.player.BufferPlan
import dev.streamingapp.tv.player.ChapterMark
import dev.streamingapp.tv.player.Command
import dev.streamingapp.tv.player.FirstFrameWatch
import dev.streamingapp.tv.player.PlayState
import dev.streamingapp.tv.player.Report
import dev.streamingapp.tv.player.Size
import dev.streamingapp.tv.player.TrackBook
import dev.streamingapp.tv.player.TrackKind
import dev.streamingapp.tv.player.chapterAfter
import dev.streamingapp.tv.player.chapterAt
import dev.streamingapp.tv.player.failureWords
import dev.streamingapp.tv.player.landing
import dev.streamingapp.tv.player.noPictureWords
import dev.streamingapp.tv.player.playState
import dev.streamingapp.tv.player.videoRefusal
import kotlin.math.roundToInt

/** One open of a Stream, with a player of Media3's to itself. */
@OptIn(UnstableApi::class)
class OpenStream(
    context: Context,
    looper: Looper,
    private val command: Command.Open,
    private val settings: Settings,
    plan: BufferPlan,
    private val events: Events,
) {
    interface Events {
        fun moved()

        fun cues(cues: List<Cue>)

        fun failed(open: OpenStream)
    }

    private val player: ExoPlayer = newExoPlayer(context, looper, plan, settings)
    private val book = TrackBook()
    private val firstFrame = FirstFrameWatch()
    private var chapters = emptyList<ChapterMark>()
    private var failure: String? = null
    private var loaded = false
    private var drawn = false
    private var hasSurface = false
    private var dropped = 0L
    private var decoder: String? = null
    private var videoBitrate: Long? = null

    init {
        player.addListener(Listener())
        player.addAnalyticsListener(Analytics())
    }

    fun start() {
        apply()
        val item = MediaItem.fromUri(command.url)
        val at = command.start?.let { (it * 1000).toLong() } ?: C.TIME_UNSET
        player.setMediaItem(item, at)
        player.playWhenReady = true
        player.prepare()
    }

    fun release() = player.release()

    fun surface(surface: Surface?) {
        hasSurface = surface != null
        player.setVideoSurface(surface)
    }

    /** What the settings say, and what this command asks beyond them. */
    fun take(command: Command) {
        apply()
        when (command) {
            is Command.Pause -> player.playWhenReady = !command.on
            is Command.SeekTo -> seek(command.seconds)
            is Command.SeekBy -> seek(player.currentPosition / 1000.0 + command.seconds)
            is Command.Chapter ->
                chapterAfter(command.to, chapterAt(chapters, player.currentPosition / 1000.0), chapters.size)
                    ?.let { seek(chapters[it].time) }
            is Command.AudioTrack -> choose(TrackKind.AUDIO, command.id)
            is Command.SubtitleTrack -> choose(TrackKind.SUBTITLE, command.id)
            else -> Unit
        }
    }

    /** A decoder that never draws is silent: found by waiting. */
    fun watch() {
        val silent = firstFrame.look(
            nowMs = SystemClock.elapsedRealtime(),
            shouldPlay = player.playWhenReady && hasSurface && player.playbackState != Player.STATE_ENDED,
            hasVideo = player.currentTracks.isTypeSelected(C.TRACK_TYPE_VIDEO),
            bufferedMs = player.totalBufferedDuration,
            drawn = drawn,
        )
        if (!silent) return
        val format = player.videoFormat
        fail(noPictureWords(format?.width ?: -1, format?.height ?: -1, format?.sampleMimeType))
    }

    private fun state(): PlayState = playState(
        failed = failure != null,
        ended = player.playbackState == Player.STATE_ENDED,
        loaded = loaded,
        playWhenReady = player.playWhenReady,
    )

    fun report(): Report {
        val failed = failure
        val state = state()
        if (failed != null) return Report(open = command.open, state = state, failure = failed)

        val position = player.currentPosition.takeIf { loaded }?.let { it / 1000.0 }
        val video = player.videoSize
        return Report(
            open = command.open,
            state = state,
            position = position,
            duration = player.duration.takeIf { loaded && it != C.TIME_UNSET }?.let { it / 1000.0 },
            bufferedEnd = player.bufferedPosition.takeIf { loaded }?.let { it / 1000.0 },
            stalled = loaded && player.playWhenReady && player.playbackState == Player.STATE_BUFFERING,
            tracks = if (loaded) book.told(playerTracks(player.currentTracks)) else null,
            chapters = chapters,
            chapter = position?.let { chapterAt(chapters, it) },
            speed = (player.playbackParameters.speed * 1000).roundToInt() / 1000.0,
            sound = settings.sound,
            subtitleDelay = settings.subtitleDelay,
            crop = settings.crop,
            aspect = settings.aspect,
            resolution = Size(video.width, video.height).takeIf { video.width > 0 && video.height > 0 },
            bitrate = videoBitrate,
            droppedFrames = dropped,
            decoder = decoder,
        )
    }

    fun picture(): Picture {
        val size = player.videoSize
        val state = state()
        return Picture(
            open = failure == null,
            awake = state == PlayState.OPENING || state == PlayState.PLAYING,
            video = VideoShape(size.width, size.height, size.pixelWidthHeightRatio)
                .takeIf { size.width > 0 && size.height > 0 },
            aspect = settings.aspect,
            crop = settings.crop,
        )
    }

    private fun apply() {
        player.setPlaybackSpeed(settings.speed.toFloat())
        player.volume = settings.sound.playerVolume
        val wanted = player.trackSelectionParameters.buildUpon()
            .setPreferredAudioLanguages(*settings.audioLanguages.toTypedArray())
            .setPreferredTextLanguages(*settings.subtitleLanguages.toTypedArray())
            .build()
        if (wanted != player.trackSelectionParameters) player.trackSelectionParameters = wanted
    }

    private fun seek(seconds: Double) {
        val duration = player.duration.takeIf { it != C.TIME_UNSET }?.let { it / 1000.0 }
        player.seekTo((landing(seconds, duration) * 1000).toLong())
    }

    /** A null [id] turns that kind off. */
    private fun choose(kind: TrackKind, id: Int?) {
        val type = if (kind == TrackKind.AUDIO) C.TRACK_TYPE_AUDIO else C.TRACK_TYPE_TEXT
        val override = id?.let {
            val ref = book.ref(kind, it) ?: return
            val group = player.currentTracks.groups.firstOrNull { group ->
                group.type == type && group.mediaTrackGroup.id == ref.group
            } ?: return
            TrackSelectionOverride(group.mediaTrackGroup, ref.index)
        }
        val wanted = player.trackSelectionParameters.buildUpon()
            .clearOverridesOfType(type)
            .setTrackTypeDisabled(type, override == null)
        override?.let(wanted::addOverride)
        player.trackSelectionParameters = wanted.build()
    }

    private fun fail(words: String) {
        if (failure != null) return
        failure = words
        events.failed(this)
    }

    private inner class Listener : Player.Listener {
        override fun onPlaybackStateChanged(state: Int) {
            if (state == Player.STATE_READY) loaded = true
            events.moved()
        }

        override fun onPlayerError(error: PlaybackException) {
            val status = (error.cause as? HttpDataSource.InvalidResponseCodeException)?.responseCode
            fail(failureWords(error.errorCode, status))
        }

        override fun onTracksChanged(tracks: Tracks) {
            chapters = chapterMarks(tracks)
            videoRefusal(videoChoices(tracks))?.let(::fail)
            events.moved()
        }

        override fun onRenderedFirstFrame() {
            drawn = true
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) = events.moved()

        override fun onVideoSizeChanged(size: VideoSize) = events.moved()

        override fun onPositionDiscontinuity(
            old: Player.PositionInfo,
            new: Player.PositionInfo,
            reason: Int,
        ) = events.moved()

        override fun onCues(cues: CueGroup) = events.cues(cues.cues)
    }

    private inner class Analytics : AnalyticsListener {
        override fun onDroppedVideoFrames(time: AnalyticsListener.EventTime, count: Int, elapsedMs: Long) {
            dropped += count
        }

        override fun onVideoDecoderInitialized(
            time: AnalyticsListener.EventTime,
            name: String,
            initializedMs: Long,
            durationMs: Long,
        ) {
            decoder = name
        }

        override fun onVideoInputFormatChanged(
            time: AnalyticsListener.EventTime,
            format: Format,
            reuse: DecoderReuseEvaluation?,
        ) {
            videoBitrate = format.bitrate.takeIf { it > 0 }?.toLong()
        }
    }
}
