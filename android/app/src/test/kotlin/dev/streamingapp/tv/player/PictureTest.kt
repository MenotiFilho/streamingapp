package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PictureTest {
    private fun lay(
        video: Pair<Int, Int> = 1920 to 1080,
        pixel: Float = 1f,
        aspect: Double? = null,
        crop: Rectangle? = null,
    ) = layPicture(1920, 1080, video.first, video.second, pixel, aspect, crop)

    private fun whole(frame: Box) = PictureLayout(frame, Box(0, 0, frame.width, frame.height))

    @Test
    fun `the picture is fitted to the screen in its own shape`() {
        assertEquals(whole(Box(0, 0, 1920, 1080)), lay())
        assertEquals(whole(Box(0, 140, 1920, 800)), lay(video = 1920 to 800))
        assertEquals(whole(Box(240, 0, 1440, 1080)), lay(video = 720 to 576, pixel = 16f / 15f))
    }

    @Test
    fun `an Aspect replaces the shape`() {
        assertEquals(whole(Box(240, 0, 1440, 1080)), lay(aspect = 4.0 / 3.0))
    }

    @Test
    fun `a Crop shows its rectangle alone`() {
        val bars = lay(crop = Rectangle(1920, 800, 0, 140))
        assertEquals(PictureLayout(Box(0, 140, 1920, 800), Box(0, -140, 1920, 1080)), bars)
        val sides = lay(crop = Rectangle(1440, 1080, 240, 0))
        assertEquals(PictureLayout(Box(240, 0, 1440, 1080), Box(-240, 0, 1920, 1080)), sides)
    }

    @Test
    fun `a Crop that does not fit the picture is cut to it or left out`() {
        assertEquals(lay(), lay(crop = Rectangle(100, 100, 1920, 0)))
        assertEquals(lay(), lay(crop = Rectangle(4000, 4000, 0, 0)))
    }

    @Test
    fun `nothing is laid before the sizes are known`() {
        assertNull(lay(video = 0 to 0))
        assertNull(layPicture(0, 0, 1920, 1080, 1f, null, null))
    }
}
