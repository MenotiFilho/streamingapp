package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class AddedSubtitlesTest {
    private val added = AddedSubtitles<String>()
    private val lines = Timeline(listOf(Timed(0, 10, "hi")))

    private fun add(id: Int, language: String? = "pob", at: Long = 0) =
        added.add(id, "http://secret/$id", "title-$id", language, at)

    private fun read(id: Int, at: Long = 0) = added.read(id, ReadSubtitle(SubtitleKind.SRT, lines), at)

    private fun track(id: Int) = added.tracks().single { it.id == id }.track

    @Test
    fun `an added Track is listed at once, as the Host expects it`() {
        add(3)
        val track = track(3)
        assertEquals(TrackKind.SUBTITLE, track.kind)
        assertFalse(track.embedded)
        assertFalse(track.selected)
        assertEquals("title-3", track.title)
        assertEquals("pob", track.language)
        assertNull(track.codec)
        read(3)
        assertEquals("subrip", track(3).codec)
    }

    @Test
    fun `files are read one at a time, the chosen one first`() {
        add(1)
        add(2)
        add(3)
        assertEquals(1, added.next()?.id)
        assertNull(added.next())
        added.choose(3)
        read(1)
        assertEquals(3, added.next()?.id)
        read(3)
        assertEquals(2, added.next()?.id)
    }

    @Test
    fun `a fetch never spells its address`() {
        add(1)
        assertFalse(added.next().toString().contains("secret"))
    }

    @Test
    fun `a chosen Track says so and gives its lines once they are read`() {
        add(1)
        assertEquals(Choice.TAKEN, added.choose(1))
        assertEquals(true, track(1).selected)
        assertNull(added.lines())
        read(1)
        assertEquals(lines, added.lines())
    }

    @Test
    fun `choosing none, or a Track of the file, lets the added one go`() {
        add(1)
        added.choose(1)
        assertEquals(Choice.NOT_ADDED, added.choose(null))
        assertNull(added.chosen)
        added.choose(1)
        assertEquals(Choice.NOT_ADDED, added.choose(9))
        assertNull(added.chosen)
    }

    @Test
    fun `a file that cannot be read stays counted and answers no language`() {
        add(1)
        add(2)
        added.read(1, null, 0)
        assertEquals(2, added.tracks().size)
        assertNull(track(1).language)
        assertEquals("pob", track(2).language)
    }

    @Test
    fun `when the chosen one fails, the next of its language takes its place`() {
        add(1)
        add(2, "eng")
        add(3)
        added.choose(1)
        assertFalse(added.read(1, null, 0))
        assertEquals(3, added.chosen)
    }

    @Test
    fun `when the chosen one fails and no other speaks it, none is chosen and it is said`() {
        add(1)
        add(2, "eng")
        added.choose(1)
        assertEquals(true, added.read(1, null, 0))
        assertNull(added.chosen)
    }

    @Test
    fun `choosing one that failed changes nothing`() {
        add(1)
        add(2, "eng")
        added.choose(2)
        added.read(1, null, 0)
        assertEquals(Choice.REFUSED, added.choose(1))
        assertEquals(2, added.chosen)
    }

    @Test
    fun `a failed one is withdrawn once the Host has had time to count it`() {
        add(1, at = 0)
        added.read(1, null, 100)
        add(2, at = 20_000)
        added.tidy(40_000)
        assertEquals(2, added.tracks().size)
        added.tidy(50_000)
        assertEquals(listOf(2), added.tracks().map { it.id })
    }

    @Test
    fun `past the most it holds, a file is not read`() {
        (1..17).forEach { add(it) }
        assertEquals(17, added.tracks().size)
        assertNull(track(17).language)
    }
}
