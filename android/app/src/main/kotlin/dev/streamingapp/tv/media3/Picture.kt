package dev.streamingapp.tv.media3

import dev.streamingapp.tv.player.Look
import dev.streamingapp.tv.player.Rectangle

data class VideoShape(val width: Int, val height: Int, val pixelRatio: Float)

/** What the screen needs to lay the video out. */
data class Picture(
    /** A Stream is open: the video is what the screen shows. */
    val open: Boolean = false,
    /** Something plays, so the screen stays on. */
    val awake: Boolean = false,
    val video: VideoShape? = null,
    /** The video's, for the display's rate: null until known, 0 where it is no standard one. */
    val frameRate: Float? = null,
    val aspect: Double? = null,
    val crop: Rectangle? = null,
    val look: Look = Look(),
)
