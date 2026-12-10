package dev.caraalink.diagnostics

import dev.caraalink.nativebridge.NativeBridge

object ProtocolSniffer {
    fun hexPreview(data: ByteArray, max: Int = 32): String = NativeBridge.hexPreview(data, max)
}
