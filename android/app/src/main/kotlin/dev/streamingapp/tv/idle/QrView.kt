package dev.streamingapp.tv.idle

import android.content.Context
import android.graphics.Bitmap
import android.graphics.drawable.BitmapDrawable
import android.widget.ImageView
import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter

/** A QR code, always dark on a light tile: many cameras read no other. */
class QrView(context: Context) : ImageView(context) {
    fun show(text: String) {
        // Asked for no size, the matrix is one cell a module.
        val matrix = QRCodeWriter()
            .encode(text, BarcodeFormat.QR_CODE, 0, 0, mapOf(EncodeHintType.MARGIN to 2))
        val cells = IntArray(matrix.width * matrix.height) {
            if (matrix[it % matrix.width, it / matrix.width]) Marquee.CANVAS else Marquee.WHITE
        }
        val bitmap = Bitmap.createBitmap(cells, matrix.width, matrix.height, Bitmap.Config.RGB_565)
        setImageDrawable(BitmapDrawable(resources, bitmap).apply { isFilterBitmap = false })
        contentDescription = text
    }
}
