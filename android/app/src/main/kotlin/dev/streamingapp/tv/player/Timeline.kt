package dev.streamingapp.tv.player

/** On screen from [start] until [end], in microseconds. */
data class Timed<T>(val start: Long, val end: Long, val value: T)

/** A subtitle file's lines, asked by the moment. */
class Timeline<T>(lines: List<Timed<T>>) {
    private val lines = lines.sortedBy { it.start }

    /** The latest end up to each line: where looking back may stop. */
    private val reach = LongArray(this.lines.size).also { reach ->
        var latest = 0L
        this.lines.forEachIndexed { index, line ->
            latest = maxOf(latest, line.end)
            reach[index] = latest
        }
    }
    private val moments = this.lines.flatMap { listOf(it.start, it.end) }.distinct().sorted().toLongArray()

    /** The lines at [time], the earlier first. */
    fun at(time: Long): List<T> {
        var index = lines.binarySearch { if (it.start > time) 1 else -1 }.let { -it - 2 }
        val found = ArrayList<T>()
        while (index >= 0 && reach[index] > time) {
            if (lines[index].end > time) found.add(lines[index].value)
            index--
        }
        found.reverse()
        return found
    }

    /** The next moment after [time] at which what is on screen may change. */
    fun nextChange(time: Long): Long? {
        val at = moments.binarySearch(time)
        return moments.getOrNull(if (at >= 0) at + 1 else -at - 1)
    }
}
