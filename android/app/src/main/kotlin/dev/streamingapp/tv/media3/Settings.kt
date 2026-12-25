package dev.streamingapp.tv.media3

import dev.streamingapp.tv.player.Look
import dev.streamingapp.tv.player.Rectangle
import dev.streamingapp.tv.player.Sound

/** What the Host has told the Player that outlives one player of Media3's. */
class Settings {
    var speed = 1.0
    var sound = Sound()
    var aspect: Double? = null
    var look = Look()
    var subtitleLanguages = emptyList<String>()
    var audioLanguages = emptyList<String>()
    var megabytes: Int? = null
    var seconds: Int? = null

    // Of one Stream: the next one starts without them.
    @Volatile
    var subtitleDelay = 0.0
    var crop: Rectangle? = null

    fun newOpen() {
        subtitleDelay = 0.0
        crop = null
    }
}
