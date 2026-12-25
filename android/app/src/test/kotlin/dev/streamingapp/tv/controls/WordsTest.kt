package dev.streamingapp.tv.controls

import java.util.Locale
import org.junit.Assert.assertEquals
import org.junit.Test

class WordsTest {
    @Test
    fun `times as the window writes them`() {
        assertEquals("--:--", formatTime(null))
        assertEquals("0:05", formatTime(5.9))
        assertEquals("1:02:03", formatTime(3723.0))
    }

    @Test
    fun `a Track is led by its language, then who it is for`() {
        assertEquals(
            listOf(
                TrackName("English · hearing impaired", null),
                TrackName("Português (Brasil) · forced", "Signs"),
                TrackName("Commentary", null),
                TrackName("Track 4", null),
            ),
            trackNames(
                listOf(
                    TvTrack(1, true, language = "eng", title = "English SDH"),
                    TvTrack(2, true, language = "pt-BR", title = "Signs", forced = true),
                    TvTrack(3, true, language = "und", title = "Commentary"),
                    TvTrack(4, true),
                ),
            ),
        )
    }

    @Test
    fun `a three-letter code names what its two letters do`() {
        fun name(language: String) = trackNames(listOf(TvTrack(1, true, language = language))).single().title
        for (two in Locale.getISOLanguages()) {
            assertEquals(two, name(two), name(Locale.forLanguageTag(two).isO3Language))
        }
        assertEquals(listOf("Français", "Deutsch"), listOf(name("fre"), name("ger")))
    }

    @Test
    fun `two that would read the same are told apart`() {
        assertEquals(
            listOf("In the file · subrip", "External · subrip"),
            trackNames(
                listOf(
                    TvTrack(1, true, language = "en", codec = "subrip"),
                    TvTrack(2, true, language = "en", codec = "subrip", embedded = false),
                ),
            ).map { it.detail },
        )
    }

    @Test
    fun `what the bar covers is a fraction of the height, no more than the Host takes`() {
        assertEquals(0.25, coveredBottom(810, 1080), 0.0)
        assertEquals(0.4, coveredBottom(100, 1080), 0.0)
        assertEquals(0.0, coveredBottom(null, 1080), 0.0)
    }
}
