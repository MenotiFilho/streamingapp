package dev.streamingapp.tv.idle

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class RestTest {
    @Test
    fun `full and still for the first minute`() {
        assertEquals(Rest(1f, 0f, 0f), rest(0))
        assertEquals(Rest(1f, 0f, 0f), rest(59_999))
    }

    @Test
    fun `then dim, starting from where it stood`() {
        val start = rest(60_000)
        assertTrue(start.alpha < 1f)
        assertEquals(0f, start.x, 0f)
        assertEquals(0f, start.y, 0f)
    }

    @Test
    fun `it drifts slowly, inside its bounds and both ways`() {
        var last = rest(60_000)
        var left = false
        var right = false
        for (second in 61L..3_600L) {
            val now = rest(second * 1_000)
            assertTrue(abs(now.x) <= 1f && abs(now.y) <= 1f)
            assertTrue(abs(now.x - last.x) < 0.05f && abs(now.y - last.y) < 0.05f)
            left = left || now.x < -0.9f
            right = right || now.x > 0.9f
            last = now
        }
        assertTrue(left && right)
        assertNotEquals(rest(120_000), rest(180_000))
    }
}
