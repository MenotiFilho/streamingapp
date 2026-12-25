package dev.streamingapp.tv.player

data class ChapterMark(val time: Double, val title: String?)

sealed interface ChapterStep {
    data object Next : ChapterStep

    data object Previous : ChapterStep

    data class At(val index: Int) : ChapterStep
}

/** Every Track of a file repeats its chapters. */
fun orderedChapters(marks: List<ChapterMark>): List<ChapterMark> =
    marks.distinctBy { it.time }.sortedBy { it.time }

fun chapterAt(chapters: List<ChapterMark>, position: Double): Int? =
    chapters.indexOfLast { it.time <= position + SLACK }.takeIf { it >= 0 }

/** As the Host's own record moves, so that the two agree. */
fun chapterAfter(step: ChapterStep, current: Int?, count: Int): Int? {
    val last = count - 1
    if (last < 0) return null
    return when (step) {
        is ChapterStep.At -> step.index.takeIf { it in 0..last }
        ChapterStep.Next -> current?.let { minOf(it + 1, last) } ?: 0
        ChapterStep.Previous -> current?.let { maxOf(it - 1, 0) } ?: 0
    }
}

/** A seek to a chapter's start may land a few milliseconds short of it. */
private const val SLACK = 0.05
