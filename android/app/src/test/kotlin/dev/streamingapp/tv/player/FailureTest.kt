package dev.streamingapp.tv.player

import androidx.media3.common.PlaybackException as E
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FailureTest {
    @Test
    fun `a server's refusal says its status`() {
        assertEquals("The server refused the Stream (HTTP 403).", failureWords(E.ERROR_CODE_IO_BAD_HTTP_STATUS, 403))
        assertEquals("The server refused the Stream.", failureWords(E.ERROR_CODE_IO_BAD_HTTP_STATUS, null))
    }

    @Test
    fun `each family of errors has its words`() {
        fun words(code: Int) = failureWords(code, null)
        assertEquals("The Stream's server could not be reached.", words(E.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED))
        assertEquals("The Stream's server took too long to answer.", words(E.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT))
        assertEquals("The Stream is not at its address any more.", words(E.ERROR_CODE_IO_FILE_NOT_FOUND))
        assertEquals("This device cannot read this kind of Stream.", words(E.ERROR_CODE_PARSING_CONTAINER_UNSUPPORTED))
        assertEquals("The Stream is damaged or is not a video.", words(E.ERROR_CODE_PARSING_CONTAINER_MALFORMED))
        assertEquals("This device cannot decode this Stream.", words(E.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED))
        assertEquals("The picture is above what this device decodes.", words(E.ERROR_CODE_DECODING_FORMAT_EXCEEDS_CAPABILITIES))
        assertEquals("The sound could not be played on this device.", words(E.ERROR_CODE_AUDIO_TRACK_INIT_FAILED))
        assertEquals("This Stream is protected and cannot be played.", words(E.ERROR_CODE_DRM_SYSTEM_ERROR))
        assertTrue(words(E.ERROR_CODE_UNSPECIFIED).startsWith("The Stream could not be played ("))
    }

    @Test
    fun `video no decoder takes is refused, naming the smallest`() {
        val videos = listOf(
            VideoChoice(3840, 2160, "video/hevc", false),
            VideoChoice(2560, 1440, "video/hevc", false),
        )
        assertEquals("This device cannot play 2560×1440 HEVC video.", videoRefusal(videos))
        assertEquals("This device cannot play AV1 video.", videoRefusal(listOf(VideoChoice(-1, -1, "video/av01", false))))
    }

    @Test
    fun `one decodable picture is enough, and none at all is no refusal`() {
        assertNull(videoRefusal(listOf(VideoChoice(3840, 2160, "video/hevc", false), VideoChoice(1280, 720, "video/avc", true))))
        assertNull(videoRefusal(emptyList()))
    }

    @Test
    fun `a decoder that never draws is named by what it was given`() {
        assertEquals("This device showed no picture for 1920×1080 H.264 video.", noPictureWords(1920, 1080, "video/avc"))
    }
}
