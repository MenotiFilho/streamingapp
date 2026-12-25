package dev.streamingapp.tv.player

/** What a subtitle file held. */
data class ReadSubtitle<C>(val kind: SubtitleKind, val lines: Timeline<C>)

/** A file to read. */
data class Fetch(val id: Int, val url: String, val language: String?) {
    // A subtitle's address is in no log either.
    override fun toString() = "Fetch(id=$id)"
}

enum class Choice {
    /** An added Track is the one drawn. */
    TAKEN,

    /** It could not be read: nothing changes. */
    REFUSED,

    /** Not one of the added: the file's Tracks are what is chosen among. */
    NOT_ADDED,
}

/**
 * The Tracks the Host added to one open.
 *
 * Each is listed the moment it is asked for, because the Host waits to see as
 * many as it added before it chooses (ADR-0041). One whose file cannot be read
 * loses its language, so that no choice by language lands on it, and is
 * withdrawn later: mpv never lists such a file, and here it was listed before
 * anything was known of it.
 */
class AddedSubtitles<C> {
    private class Entry<C>(val id: Int, val url: String, val title: String?, val language: String?) {
        var read: ReadSubtitle<C>? = null
        var failed: Long? = null
        var waiting = true
    }

    private val entries = mutableListOf<Entry<C>>()
    private var reading: Entry<C>? = null
    private var lastAdded = 0L
    private var taken = 0

    var chosen: Int? = null
        private set

    fun add(id: Int, url: String, title: String?, language: String?, nowMs: Long) {
        val entry = Entry<C>(id, url, title, language)
        lastAdded = nowMs
        // More than the Host ever adds: listed, never read or held.
        if (++taken > MOST) {
            entry.waiting = false
            entry.failed = nowMs
        }
        entries += entry
    }

    /** The file to read now, the chosen one first. Null while one is being read. */
    fun next(): Fetch? {
        if (reading != null) return null
        val entry = entries.firstOrNull { it.waiting && it.id == chosen }
            ?: entries.firstOrNull { it.waiting }
            ?: return null
        entry.waiting = false
        reading = entry
        return Fetch(entry.id, entry.url, entry.language)
    }

    /**
     * [read] is null when the file could not be fetched or read. True when that
     * leaves no added Track chosen where one was.
     */
    fun read(id: Int, read: ReadSubtitle<C>?, nowMs: Long): Boolean {
        if (reading?.id == id) reading = null
        val entry = entry(id) ?: return false
        entry.waiting = false
        entry.read = read
        if (read != null) return false
        entry.failed = nowMs
        if (chosen != id) return false
        // The next of its language, as the Host would have chosen without it.
        chosen = entries.firstOrNull { it.failed == null && it.language == entry.language }?.id
        return chosen == null
    }

    fun choose(id: Int?): Choice {
        val entry = id?.let(::entry)
        if (entry == null) {
            chosen = null
            return Choice.NOT_ADDED
        }
        if (entry.failed != null) return Choice.REFUSED
        chosen = entry.id
        return Choice.TAKEN
    }

    /** The chosen one's lines, once read. */
    fun lines(): Timeline<C>? = chosen?.let(::entry)?.read?.lines

    /**
     * Drops the failed ones once nothing has been added for long enough that the
     * Host, which asks its Addons in one go, has seen them all.
     */
    fun tidy(nowMs: Long) {
        if (nowMs - lastAdded < QUIET_MS) return
        entries.removeAll { entry -> entry.failed?.let { nowMs - it >= QUIET_MS } == true }
    }

    fun tracks(): List<HostTrack> = entries.map {
        HostTrack(
            it.id,
            PlayerTrack(
                ref = TrackRef("", it.id),
                kind = TrackKind.SUBTITLE,
                decodable = true,
                language = it.language.takeIf { _ -> it.failed == null },
                title = it.title,
                codec = it.read?.kind?.codec,
                selected = it.id == chosen,
                embedded = false,
            ),
        )
    }

    private fun entry(id: Int) = entries.firstOrNull { it.id == id }

    private companion object {
        /** The Host adds at most twelve (ADR-0041). */
        const val MOST = 16
        const val QUIET_MS = 30_000L
    }
}
