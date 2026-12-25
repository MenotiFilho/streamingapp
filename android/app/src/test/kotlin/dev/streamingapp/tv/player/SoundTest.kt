package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Test

class SoundTest {
    @Test
    fun `the Host's level is Media3's volume`() {
        assertEquals(1f, Sound().playerVolume, 0f)
        assertEquals(0.5f, Sound().at(50.0).playerVolume, 0f)
        assertEquals(0f, Sound().at(-1.0).playerVolume, 0f)
    }

    @Test
    fun `Media3 does not amplify, and the level says so`() {
        assertEquals(100.0, Sound().at(130.0).level, 0.0)
    }

    @Test
    fun `mute is apart from the level`() {
        val muted = Sound().at(40.0).copy(muted = true)
        assertEquals(0f, muted.playerVolume, 0f)
        assertEquals(40.0, muted.level, 0.0)
        assertEquals(0.4f, muted.copy(muted = false).playerVolume, 0f)
    }
}
