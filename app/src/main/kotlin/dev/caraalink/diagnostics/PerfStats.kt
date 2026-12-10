package dev.caraalink.diagnostics

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.TypedValue
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.TextView
import dev.caraalink.nativebridge.NativeBridge
import dev.caraalink.settings.AppSettings

/**
 * Thin Kotlin shell over Rust `bridge-core::diagnostics::PerfStats`, plus
 * Android overlay HUD attachment.
 */
object PerfStats {
    fun recordMirrorFrame(size: Int) = NativeBridge.perfRecordMirrorFrame(size)
    fun recordAaFrame(size: Int) = NativeBridge.perfRecordAaFrame(size)
    fun addMirrorDropped(delta: Long) = NativeBridge.perfAddMirrorDropped(delta)
    fun incAaReconnects() = NativeBridge.perfIncAaReconnects()
    fun incAaDecoderMisses() = NativeBridge.perfIncAaDecoderMisses()
    fun summary(): String = NativeBridge.perfSummary()
    fun reset() = NativeBridge.perfReset()

    fun attachHud(context: Context, root: FrameLayout) {
        if (!AppSettings.debugOverlay(context)) return
        val text = TextView(context).apply {
            setTextColor(0xFF9AFF9A.toInt())
            setBackgroundColor(0x99000000.toInt())
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f)
            setPadding(dp(context, 6), dp(context, 2), dp(context, 6), dp(context, 2))
        }
        val handler = Handler(Looper.getMainLooper())
        val tick = object : Runnable {
            override fun run() {
                text.text = summary()
                handler.postDelayed(this, 500)
            }
        }
        text.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) { tick.run() }
            override fun onViewDetachedFromWindow(v: View) { handler.removeCallbacks(tick) }
        })
        root.addView(
            text,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                android.view.Gravity.TOP or android.view.Gravity.END,
            ),
        )
    }

    private fun dp(context: Context, v: Int) =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v.toFloat(), context.resources.displayMetrics).toInt()
}
