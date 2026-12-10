package dev.caraalink.wireless

import dev.caraalink.nativebridge.NativeBridge
import java.net.InetAddress

/** CarbitLink's ECP_PXC_MDNS_RESPOND on port 10930, implemented in Rust `carlink-proto`. */
object CarHello {
    const val PORT = 10930
    const val REQUEST = 0x70000010
    const val ANSWER = 0x70000011
    const val CARBITLINK_PACKAGE = "net.easyconn.carman.wws"

    fun send(host: String, local: InetAddress?, packageName: String, port: Int = PORT): Boolean =
        NativeBridge.carHelloSend(host, local?.hostAddress, packageName, port)
}
