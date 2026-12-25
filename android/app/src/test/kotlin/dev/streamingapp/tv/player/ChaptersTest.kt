package dev.streamingapp.tv.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ChaptersTest {
    private val three = listOf(ChapterMark(0.0, "a"), ChapterMark(60.0, null), ChapterMark(120.0, "c"))

    @Test
    fun `chapters are told once each, in order`() {
        val told = orderedChapters(listOf(three[2], three[0], three[1], three[0]))
        assertEquals(three, told)
    }

    @Test
    fun `the chapter playing is the last one begun`() {
        assertEquals(0, chapterAt(three, 0.0))
        assertEquals(0, chapterAt(three, 59.0))
        assertEquals(1, chapterAt(three, 60.0))
        assertEquals(2, chapterAt(three, 500.0))
        assertNull(chapterAt(listOf(ChapterMark(5.0, null)), 1.0))
        assertNull(chapterAt(emptyList(), 1.0))
    }

    @Test
    fun `a step lands as the Host's own record does`() {
        assertEquals(1, chapterAfter(ChapterStep.Next, 0, 3))
        assertEquals(2, chapterAfter(ChapterStep.Next, 2, 3))
        assertEquals(0, chapterAfter(ChapterStep.Previous, 0, 3))
        assertEquals(1, chapterAfter(ChapterStep.Previous, 2, 3))
        assertEquals(0, chapterAfter(ChapterStep.Next, null, 3))
        assertEquals(2, chapterAfter(ChapterStep.At(2), 0, 3))
        assertNull(chapterAfter(ChapterStep.At(3), 0, 3))
        assertNull(chapterAfter(ChapterStep.Next, null, 0))
    }
}
