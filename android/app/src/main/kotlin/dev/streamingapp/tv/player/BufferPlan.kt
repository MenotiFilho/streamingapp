package dev.streamingapp.tv.player

data class BufferPlan(val minMs: Int, val maxMs: Int, val startMs: Int, val resumeMs: Int, val bytes: Int)

/**
 * The Stream buffer as Media3 takes it. A 1 GB stick is why it is bounded in
 * bytes, with time giving way. Untold, it takes ADR-0058 §3's figure.
 */
fun bufferPlan(megabytes: Int?, seconds: Int?, memoryBytes: Long): BufferPlan {
    val size = megabytes ?: if (memoryBytes < SMALL_DEVICE) 64 else 128
    // Media3 refuses a buffer shorter than what it waits for before resuming.
    val max = ((seconds ?: 60) * 1_000L).coerceIn(RESUME_MS.toLong(), Int.MAX_VALUE.toLong()).toInt()
    val bytes = (size * 1_000_000L).coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
    return BufferPlan(minOf(MIN_MS, max), max, START_MS, RESUME_MS, bytes)
}

private const val SMALL_DEVICE = 2L shl 30
private const val MIN_MS = 15_000
private const val START_MS = 1_500
private const val RESUME_MS = 3_000
