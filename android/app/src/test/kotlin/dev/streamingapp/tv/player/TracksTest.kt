package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class TracksTest {
    private fun audio(group: String, decodable: Boolean = true) =
        PlayerTrack(TrackRef(group, 0), TrackKind.AUDIO, decodable)

    private fun subtitle(group: String) = PlayerTrack(TrackRef(group, 0), TrackKind.SUBTITLE, true)

    @Test
    fun `only Tracks the device can decode are told`() {
        val told = TrackBook().told(listOf(audio("1", decodable = false), audio("2"), subtitle("3")))
        assertEquals(listOf("2", "3"), told.map { it.track.ref.group })
        assertEquals(listOf(1, 2), told.map { it.id })
    }

    @Test
    fun `an id stays with its track when the list changes`() {
        val book = TrackBook()
        book.told(listOf(audio("1"), audio("2")))
        val told = book.told(listOf(audio("0"), audio("2"), audio("1")))
        assertEquals(listOf(3, 2, 1), told.map { it.id })
    }

    @Test
    fun `an id leads back to the player's track of that kind`() {
        val book = TrackBook()
        book.told(listOf(audio("1"), subtitle("2")))
        assertEquals(TrackRef("1", 0), book.ref(TrackKind.AUDIO, 1))
        assertEquals(TrackRef("2", 0), book.ref(TrackKind.SUBTITLE, 2))
        assertNull(book.ref(TrackKind.SUBTITLE, 1))
        assertNull(book.ref(TrackKind.AUDIO, 9))
        book.told(listOf(subtitle("2")))
        assertNull(book.ref(TrackKind.AUDIO, 1))
    }

    @Test
    fun `an added Track's id is never one of the file's`() {
        val book = TrackBook()
        book.told(listOf(audio("1")))
        val added = book.reserve()
        val told = book.told(listOf(audio("1"), subtitle("2")))
        assertEquals(2, added)
        assertEquals(listOf(1, 3), told.map { it.id })
        assertNull(book.ref(TrackKind.SUBTITLE, added))
    }
}
