package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import kotlin.math.floor

private const val FILM = 24000f / 1001
private const val NTSC = 30000f / 1001
private const val NTSC_DOUBLE = 60000f / 1001

class RefreshRateTest {
    private val rates = listOf(FILM, 24f, 25f, NTSC, 30f, 50f, NTSC_DOUBLE, 60f)
    private val modes = rates.mapIndexed { index, rate -> DisplayMode(index + 1, 1920, 1080, rate) }

    private fun on(rate: Float) = modes.first { it.rate == rate }

    private fun chosen(video: Float, current: Float, among: List<DisplayMode> = modes): Float? =
        chooseMode(video, on(current), among)?.let { id -> among.first { it.id == id }.rate }

    @Test
    fun `each frame rate finds its own mode`() {
        assertEquals(FILM, chosen(FILM, current = 60f))
        assertEquals(24f, chosen(24f, current = 60f))
        assertEquals(25f, chosen(25f, current = 60f))
        assertEquals(50f, chosen(50f, current = 60f))
        assertEquals(NTSC_DOUBLE, chosen(NTSC_DOUBLE, current = 60f))
        assertEquals(60f, chosen(60f, current = 50f))
    }

    @Test
    fun `an exact multiple already on is left alone`() {
        assertNull(chosen(30f, current = 60f))
        assertNull(chosen(NTSC, current = NTSC_DOUBLE))
        assertNull(chosen(25f, current = 50f))
        assertNull(chosen(24f, current = 24f))
    }

    @Test
    fun `an exact match is preferred to a near one`() {
        assertEquals(NTSC, chosen(NTSC, current = 60f))
        assertEquals(NTSC_DOUBLE, chosen(NTSC_DOUBLE, current = 24f))
    }

    @Test
    fun `the exact multiples 48, 50, 60 and 120 are matches`() {
        fun with(rate: Float) = listOf(on(60f), DisplayMode(20, 1920, 1080, rate))

        assertEquals(20, chooseMode(24f, on(60f), with(48f)))
        assertEquals(20, chooseMode(24f, on(60f), with(120f)))
        assertEquals(20, chooseMode(25f, on(60f), with(50f)))
        assertEquals(20, chooseMode(30f, on(50f), listOf(on(50f), DisplayMode(20, 1920, 1080, 60f))))
    }

    @Test
    fun `the lowest multiple is taken`() {
        val among = listOf(on(60f), DisplayMode(20, 1920, 1080, 120f), DisplayMode(21, 1920, 1080, 48f))

        assertEquals(21, chooseMode(24f, on(60f), among))
    }

    @Test
    fun `a rate a thousandth away will do where there is no other`() {
        assertEquals(24f, chosen(FILM, current = 60f, among = listOf(on(24f), on(60f))))
        assertNull(chosen(NTSC, current = 60f, among = listOf(on(60f))))
    }

    @Test
    fun `the resolution is never changed`() {
        val among = listOf(on(60f), DisplayMode(20, 1280, 720, 24f), DisplayMode(21, 3840, 2160, 24f))

        assertNull(chooseMode(24f, on(60f), among))
    }

    @Test
    fun `nothing better, or no rate, chooses nothing`() {
        assertNull(chosen(24f, current = 60f, among = listOf(on(60f), on(50f))))
        assertNull(chooseMode(0f, on(60f), modes))
    }

    /** Matroska's timestamps are whole milliseconds. */
    private fun measured(rate: Float, frames: Int = 400, from: Int = 0, meter: FrameRateMeter = FrameRateMeter()): Float? =
        (from until from + frames).firstNotNullOfOrNull { meter.frame(floor(it * 1000.0 / rate).toLong() * 1000) }

    @Test
    fun `the rate is measured from the frames' own times`() {
        for (rate in rates) assertEquals(rate, measured(rate))
    }

    @Test
    fun `it takes five seconds of frames`() {
        assertNull(measured(24f, frames = 120))
        assertEquals(24f, measured(24f, frames = 122))
    }

    @Test
    fun `a seek starts the measuring again`() {
        val meter = FrameRateMeter()

        assertNull(measured(25f, frames = 100, meter = meter))
        assertNull(measured(25f, frames = 100, from = 9_000, meter = meter))
        assertEquals(25f, measured(25f, frames = 60, from = 9_100, meter = meter))
    }

    @Test
    fun `a rate that is none of them is unknown`() {
        assertEquals(0f, measured(15f))
        assertEquals(0f, standardRate(17f))
        assertEquals(FILM, standardRate(23.976f))
        assertEquals(48f, standardRate(48f))
    }
}
