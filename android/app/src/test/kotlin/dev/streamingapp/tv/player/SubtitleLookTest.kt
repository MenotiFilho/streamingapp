package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SubtitleLookTest {
    @Test
    fun `the Host's colour, as Android takes it`() {
        assertEquals(0xFFFFCC00.toInt(), subtitleColor("#FFCC00"))
        assertNull(subtitleColor("FFCC00"))
        assertNull(subtitleColor("#FFF"))
        assertNull(subtitleColor("#GGGGGG"))
    }

    @Test
    fun `the size is the desktop's share of the screen, times the Host's`() {
        assertEquals(1080 * 38f / 720 / 1.17f, textPixels(1080, 1.0), 0.01f)
        assertEquals(textPixels(1080, 1.0) * 1.5f, textPixels(1080, 1.5), 0.01f)
    }

    @Test
    fun `only what the bar covers of the picture's own frame lifts it`() {
        // A frame filling the screen.
        assertEquals(0.2f, liftInFrame(0.2, 1000, 0, 1000), 0.001f)
        // Letterboxed: the bar first covers the black band under the picture.
        assertEquals(0.125f, liftInFrame(0.2, 1000, 100, 800), 0.001f)
        assertEquals(0f, liftInFrame(0.05, 1000, 100, 800), 0.001f)
        assertEquals(0f, liftInFrame(0.0, 1000, 0, 1000), 0.001f)
    }

    private val bottom = CuePlace(line = 0.95f, fractional = true, anchorEnd = true)

    @Test
    fun `a line at the bottom goes up by what is covered`() {
        assertEquals(0.75f, placeCue(bottom, 0.2f, 1.0).line!!, 0.001f)
        assertEquals(0.95f, placeCue(bottom, 0f, 1.0).line!!, 0.001f)
    }

    @Test
    fun `a line the file places itself stays`() {
        val top = CuePlace(line = 0.05f, fractional = true, anchorEnd = false)
        assertEquals(0.05f, placeCue(top, 0.3f, 1.0).line!!, 0.001f)
        val sign = CuePlace(line = 0.5f, fractional = true, anchorEnd = true)
        assertEquals(0.5f, placeCue(sign, 0.3f, 1.0).line!!, 0.001f)
        val numbered = CuePlace(line = -2f, fractional = false, anchorEnd = true)
        assertEquals(-2f, placeCue(numbered, 0.3f, 1.0).line!!, 0.001f)
        // Left to the view, whose bottom margin moves it.
        assertNull(placeCue(CuePlace(), 0.3f, 1.0).line)
    }

    @Test
    fun `a text's own size is scaled too`() {
        assertEquals(0.075f, placeCue(bottom.copy(textSize = 0.05f), 0f, 1.5).textSize!!, 0.001f)
        assertNull(placeCue(bottom, 0f, 1.5).textSize)
    }

    @Test
    fun `a bitmap goes up only as far as it must, and keeps its size`() {
        val low = CuePlace(line = 0.85f, fractional = true, bitmap = true, height = 0.1f, textSize = 0.05f)
        assertEquals(0.7f, placeCue(low, 0.2f, 2.0).line!!, 0.001f)
        assertEquals(0.05f, placeCue(low, 0.2f, 2.0).textSize!!, 0.001f)
        assertEquals(0.85f, placeCue(low, 0.02f, 1.0).line!!, 0.001f)
        val unsized = CuePlace(line = 0.85f, fractional = true, bitmap = true)
        assertEquals(0.65f, placeCue(unsized, 0.2f, 1.0).line!!, 0.001f)
        val high = CuePlace(line = 0.1f, fractional = true, bitmap = true, height = 0.1f)
        assertEquals(0.1f, placeCue(high, 0.5f, 1.0).line!!, 0.001f)
    }
}
