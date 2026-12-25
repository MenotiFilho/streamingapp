package dev.streamingapp.tv.player

import androidx.media3.common.PlaybackException as E

data class VideoChoice(val width: Int, val height: Int, val mime: String?, val decodable: Boolean)

/**
 * Why a Stream would not play, in words a person reads. Nothing of the
 * exception's own message goes in: it may hold the Stream's address.
 */
fun failureWords(code: Int, httpStatus: Int?): String = when (code) {
    E.ERROR_CODE_IO_BAD_HTTP_STATUS ->
        "The server refused the Stream${httpStatus?.let { " (HTTP $it)" }.orEmpty()}."
    E.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED -> "The Stream's server could not be reached."
    E.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT, E.ERROR_CODE_TIMEOUT ->
        "The Stream's server took too long to answer."
    E.ERROR_CODE_IO_FILE_NOT_FOUND -> "The Stream is not at its address any more."
    E.ERROR_CODE_IO_NO_PERMISSION -> "The server did not allow the Stream to be read."
    E.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED, E.ERROR_CODE_PARSING_MANIFEST_UNSUPPORTED,
    E.ERROR_CODE_IO_INVALID_HTTP_CONTENT_TYPE,
    -> "This device cannot read this kind of Stream."
    E.ERROR_CODE_PARSING_CONTAINER_MALFORMED, E.ERROR_CODE_PARSING_MANIFEST_MALFORMED ->
        "The Stream is damaged or is not a video."
    E.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES -> "The picture is above what this device decodes."
    E.ERROR_CODE_DECODER_INIT_FAILED, E.ERROR_CODE_DECODER_QUERY_FAILED,
    E.ERROR_CODE_DECODING_FAILED, E.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED,
    E.ERROR_CODE_DECODING_RESOURCES_RECLAIMED,
    -> "This device cannot decode this Stream."
    in E.ERROR_CODE_AUDIO_TRACK_INIT_FAILED..<E.ERROR_CODE_DRM_UNSPECIFIED ->
        "The sound could not be played on this device."
    in E.ERROR_CODE_DRM_UNSPECIFIED..<E.ERROR_CODE_DRM_UNSPECIFIED + 1000 ->
        "This Stream is protected and cannot be played."
    else -> "The Stream could not be played (${E.getErrorCodeName(code)})."
}

/**
 * Video is decoded in hardware or not at all (ADR-0057 §1): when the hardware
 * takes none of the Stream's pictures, it is a failure and not a Stream that
 * plays its sound alone.
 */
fun videoRefusal(videos: List<VideoChoice>): String? {
    if (videos.any { it.decodable }) return null
    val smallest = videos.minByOrNull { it.width.toLong() * it.height } ?: return null
    return "This device cannot play ${describe(smallest.width, smallest.height, smallest.mime)}."
}

fun noPictureWords(width: Int, height: Int, mime: String?): String =
    "This device showed no picture for ${describe(width, height, mime)}."

private fun describe(width: Int, height: Int, mime: String?): String {
    val size = if (width > 0 && height > 0) "$width×$height " else ""
    val codec = when (mime) {
        "video/avc" -> "H.264 "
        "video/hevc" -> "HEVC "
        "video/av01" -> "AV1 "
        "video/x-vnd.on2.vp9" -> "VP9 "
        "video/dolby-vision" -> "Dolby Vision "
        "video/mpeg2" -> "MPEG-2 "
        else -> ""
    }
    return "$size${codec}video"
}
