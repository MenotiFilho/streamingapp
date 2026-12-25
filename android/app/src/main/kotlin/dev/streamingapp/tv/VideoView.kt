package dev.streamingapp.tv

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Region
import android.util.TypedValue
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import androidx.annotation.OptIn
import androidx.media3.common.text.Cue
import androidx.media3.common.util.UnstableApi
import androidx.media3.ui.SubtitleView
import dev.streamingapp.tv.media3.Media3Player
import dev.streamingapp.tv.media3.Picture
import dev.streamingapp.tv.media3.placed
import dev.streamingapp.tv.media3.subtitleStyle
import dev.streamingapp.tv.player.BOTTOM_MARGIN
import dev.streamingapp.tv.player.Box
import dev.streamingapp.tv.player.layPicture
import dev.streamingapp.tv.player.liftInFrame
import dev.streamingapp.tv.player.textPixels

/**
 * The video's surface, cut by a frame where the picture goes, and the subtitles
 * above it.
 */
@SuppressLint("ViewConstructor")
@OptIn(UnstableApi::class)
class VideoView(
    private val activity: Activity,
    private val player: Media3Player,
    private val playing: (Boolean) -> Unit,
) : FrameLayout(activity), Media3Player.Screen, SurfaceHolder.Callback {
    private val surface = SurfaceView(activity)
    private val frame = FrameLayout(activity)
    private val subtitles = SubtitleView(activity)
    private var shown = Picture()
    private var said = emptyList<Cue>()

    /** How much of the subtitles' frame they move up by. */
    private var lift = 0f

    init {
        setBackgroundColor(0xff000000.toInt())
        frame.addView(surface)
        addView(frame)
        addView(subtitles)
        surface.holder.addCallback(this)
    }

    // Posted: a layout asked for during a layout pass is lost.
    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        post { lay() }
    }

    /**
     * Android takes the whole of a surface as see-through, what the frame cuts
     * away too, and would show it there. Only the frame is.
     */
    override fun gatherTransparentRegion(region: Region?): Boolean {
        val opaque = super.gatherTransparentRegion(region)
        if (region != null) {
            val at = IntArray(2).also(frame::getLocationInWindow)
            region.op(at[0], at[1], at[0] + frame.width, at[1] + frame.height, Region.Op.INTERSECT)
        }
        return opaque
    }

    override fun picture(picture: Picture) {
        shown = picture
        if (picture.awake) {
            activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        playing(picture.open)
        lay()
    }

    override fun cues(cues: List<Cue>) {
        said = cues
        subtitles.setCues(cues.map { placed(it, lift, shown.look.scale) })
    }

    override fun surfaceCreated(holder: SurfaceHolder) = player.surface(holder.surface)

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit

    override fun surfaceDestroyed(holder: SurfaceHolder) = player.surfaceLost()

    private fun lay() {
        val video = shown.video
        val layout = video?.let {
            layPicture(width, height, it.width, it.height, it.pixelRatio, shown.aspect, shown.crop)
        }
        val whole = Box(0, 0, LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT)
        place(frame, layout?.frame ?: whole)
        place(subtitles, layout?.frame ?: whole)
        place(surface, layout?.surface ?: whole)
        dress(layout?.frame ?: Box(0, 0, width, height))
    }

    private fun dress(frame: Box) {
        val look = shown.look
        lift = liftInFrame(look.covered, height, frame.y, frame.height)
        subtitles.setStyle(subtitleStyle(look.color))
        subtitles.setFixedTextSize(TypedValue.COMPLEX_UNIT_PX, textPixels(height, look.scale))
        subtitles.setBottomPaddingFraction(BOTTOM_MARGIN + lift)
        cues(said)
    }

    private fun place(view: View, box: Box) {
        val now = view.layoutParams as? LayoutParams
        if (now != null && now.width == box.width && now.height == box.height &&
            now.leftMargin == box.x && now.topMargin == box.y
        ) {
            return
        }
        val params = LayoutParams(box.width, box.height).apply {
            leftMargin = box.x
            topMargin = box.y
        }
        view.layoutParams = params
    }
}
