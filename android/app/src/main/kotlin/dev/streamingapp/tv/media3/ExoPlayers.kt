package dev.streamingapp.tv.media3

import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlaybackException
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.ForwardingRenderer
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.text.TextOutput
import androidx.media3.exoplayer.trackselection.DefaultTrackSelector
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import androidx.media3.exoplayer.video.VideoRendererEventListener
import dev.streamingapp.tv.BuildConfig
import dev.streamingapp.tv.player.BufferPlan
import java.net.SocketTimeoutException

/** Video is decoded in hardware or not at all: a software decoder plays and stutters (#556). */
@OptIn(UnstableApi::class)
private val hardwareVideo = MediaCodecSelector { mime, secure, tunneling ->
    val decoders = MediaCodecSelector.DEFAULT.getDecoderInfos(mime, secure, tunneling)
    if (MimeTypes.isVideo(mime) && !BuildConfig.SOFTWARE_VIDEO) decoders.filterNot { it.softwareOnly } else decoders
}

@OptIn(UnstableApi::class)
private class Renderers(context: Context, private val settings: Settings) : DefaultRenderersFactory(context) {
    init {
        // Media3's FFmpeg decoders, for the audio the device cannot decode.
        setExtensionRendererMode(EXTENSION_RENDERER_MODE_ON)
        setMediaCodecSelector(hardwareVideo)
    }

    // No extension for video, and no falling back to another decoder.
    override fun buildVideoRenderers(
        context: Context,
        extensionRendererMode: Int,
        mediaCodecSelector: MediaCodecSelector,
        enableDecoderFallback: Boolean,
        eventHandler: Handler,
        eventListener: VideoRendererEventListener,
        allowedVideoJoiningTimeMs: Long,
        out: ArrayList<Renderer>,
    ) = super.buildVideoRenderers(
        context,
        EXTENSION_RENDERER_MODE_OFF,
        mediaCodecSelector,
        false,
        eventHandler,
        eventListener,
        allowedVideoJoiningTimeMs,
        out,
    )

    // Media3 has no subtitle delay: the text renderer is told another time (#556).
    override fun buildTextRenderers(
        context: Context,
        output: TextOutput,
        outputLooper: Looper,
        extensionRendererMode: Int,
        out: ArrayList<Renderer>,
    ) {
        val own = ArrayList<Renderer>()
        super.buildTextRenderers(context, output, outputLooper, extensionRendererMode, own)
        own.mapTo(out) { renderer ->
            object : ForwardingRenderer(renderer) {
                @Throws(ExoPlaybackException::class)
                override fun render(positionUs: Long, elapsedRealtimeUs: Long) =
                    super.render(positionUs - (settings.subtitleDelay * 1_000_000).toLong(), elapsedRealtimeUs)
            }
        }
    }
}

/**
 * mpv's `network-timeout` on the desktop: it outlasts the Host's 60 s give-up on
 * a torrent nobody shares, whose words are then the ones read (ADR-0042 §5).
 */
private const val READ_TIMEOUT_MS = 90_000

/** A server that said nothing for that long is not asked again. */
@OptIn(UnstableApi::class)
private val retries = object : DefaultLoadErrorHandlingPolicy() {
    override fun getRetryDelayMsFor(info: LoadErrorHandlingPolicy.LoadErrorInfo): Long =
        if (info.loadEventInfo.loadDurationMs >= READ_TIMEOUT_MS && info.exception.cause is SocketTimeoutException) {
            C.TIME_UNSET
        } else {
            super.getRetryDelayMsFor(info)
        }
}

@OptIn(UnstableApi::class)
internal fun newExoPlayer(context: Context, looper: Looper, plan: BufferPlan, settings: Settings): ExoPlayer {
    val buffer = DefaultLoadControl.Builder()
        .setBufferDurationsMs(plan.minMs, plan.maxMs, plan.startMs, plan.resumeMs)
        .setTargetBufferBytes(plan.bytes)
        .setPrioritizeTimeOverSizeThresholds(false)
        // Back to the last keyframe. When the TV drops the sound's output, as it does on a
        // new refresh rate, Media3 seeks to where it is, and without that frame it would
        // throw away and fetch again all that lies ahead.
        .setBackBuffer(0, true)
        .build()
    val selector = DefaultTrackSelector(context)
    // A track above what the device declares is not played: it is a failure.
    selector.setParameters(selector.buildUponParameters().setExceedRendererCapabilitiesIfNecessary(false))
    // Debrid addresses often redirect between http and https.
    val http = DefaultHttpDataSource.Factory()
        .setAllowCrossProtocolRedirects(true)
        .setReadTimeoutMs(READ_TIMEOUT_MS)
    return ExoPlayer.Builder(context, Renderers(context, settings))
        .setLooper(looper)
        .setLoadControl(buffer)
        .setTrackSelector(selector)
        .setMediaSourceFactory(
            DefaultMediaSourceFactory(DefaultDataSource.Factory(context, http)).setLoadErrorHandlingPolicy(retries),
        )
        // The screen asks for the display's mode itself: seamless changes alone leave most TVs as they are.
        .setVideoChangeFrameRateStrategy(C.VIDEO_CHANGE_FRAME_RATE_STRATEGY_OFF)
        .build()
}
