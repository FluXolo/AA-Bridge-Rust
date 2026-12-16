package dev.caraalink.link

import dev.caraalink.nativebridge.NativeBridge

/**
 * The head unit's real screen shape, stored in Rust `carlink-proto::CarScreenInfo`.
 */
object CarScreenInfo {
    val isPortrait: Boolean?
        get() = when (NativeBridge.carScreenIsPortrait()) {
            1 -> true
            0 -> false
            else -> null
        }

    val width: Int
        get() = NativeBridge.carScreenWidth()

    val height: Int
        get() = NativeBridge.carScreenHeight()

    val fps: Int
        get() = NativeBridge.carScreenFps()

    fun update(width: Int, height: Int) {
        NativeBridge.carScreenUpdate(width, height)
    }
}
