package dev.streamingapp.tv.player

/**
 * The Host's level, where 100 is full. Media3 does not amplify, so a level above
 * it is held at full and told as such.
 */
data class Sound(val level: Double = FULL, val muted: Boolean = false) {
    val playerVolume: Float get() = if (muted) 0f else (level / FULL).toFloat()

    fun at(level: Double): Sound = copy(level = level.coerceIn(0.0, FULL))

    private companion object {
        const val FULL = 100.0
    }
}
