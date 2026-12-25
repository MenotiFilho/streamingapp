package dev.streamingapp.tv.controls

/**
 * What waits to be dispatched. Dispatch blocks, so one Action is out at a time
 * and a slow Host gets the latest of each kind, never a queue of them.
 */
class Outbox {
    /** Episode steps have a lane of their own: finding Streams must not hold a Stop. */
    private class Lane {
        var out = false
        val waiting = LinkedHashMap<String, TvAction>()
    }

    private val controls = Lane()
    private val steps = Lane()

    private fun lane(action: TvAction) = if (action.opens) steps else controls

    /** The Action to dispatch now, or null when it waits or is dropped. */
    fun offer(action: TvAction): TvAction? {
        val lane = lane(action)
        if (action.opens && lane.out) return null
        if (action == TvAction.STOP) lane.waiting.clear()
        if (!lane.out) {
            lane.out = true
            return action
        }
        lane.waiting.remove(action.type)
        lane.waiting[action.type] = action
        return null
    }

    /** [action] came back: the next one to dispatch. */
    fun done(action: TvAction): TvAction? {
        val lane = lane(action)
        val next = lane.waiting.keys.firstOrNull()?.let(lane.waiting::remove)
        lane.out = next != null
        return next
    }
}
