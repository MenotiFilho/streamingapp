package dev.streamingapp.tv.player

import kotlin.math.roundToInt

data class Rectangle(val width: Int, val height: Int, val x: Int, val y: Int)

data class Box(val x: Int, val y: Int, val width: Int, val height: Int)

/** [frame] in the screen; [surface] in the frame, which cuts it. */
data class PictureLayout(val frame: Box, val surface: Box)

/**
 * Aspect is the shape of the whole picture and Crop the part of it shown, both
 * done by layout: the frame has the shown part's shape, and the surface is larger
 * than it by what is cut away. Null while a size is unknown.
 */
fun layPicture(
    screenWidth: Int,
    screenHeight: Int,
    videoWidth: Int,
    videoHeight: Int,
    pixelRatio: Float,
    aspect: Double?,
    crop: Rectangle?,
): PictureLayout? {
    if (screenWidth <= 0 || screenHeight <= 0 || videoWidth <= 0 || videoHeight <= 0) return null

    val kept = crop?.within(videoWidth, videoHeight) ?: Rectangle(videoWidth, videoHeight, 0, 0)
    val whole = aspect ?: (videoWidth * pixelRatio.toDouble() / videoHeight)
    val shape = whole * kept.width / videoWidth * videoHeight / kept.height

    val width = minOf(screenWidth, (screenHeight * shape).roundToInt())
    val height = minOf(screenHeight, (screenWidth / shape).roundToInt())
    val across = width.toDouble() / kept.width
    val down = height.toDouble() / kept.height

    return PictureLayout(
        frame = Box((screenWidth - width) / 2, (screenHeight - height) / 2, width, height),
        surface = Box(
            (-kept.x * across).roundToInt(),
            (-kept.y * down).roundToInt(),
            (videoWidth * across).roundToInt(),
            (videoHeight * down).roundToInt(),
        ),
    )
}

/** A rectangle chosen on another Stream may not fit this one. */
private fun Rectangle.within(videoWidth: Int, videoHeight: Int): Rectangle? {
    if (x !in 0..<videoWidth || y !in 0..<videoHeight || width <= 0 || height <= 0) return null
    return Rectangle(minOf(width, videoWidth - x), minOf(height, videoHeight - y), x, y)
}
