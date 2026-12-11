package dev.caraalink.wireless

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.ServerSocket
import kotlin.concurrent.thread

class CarHelloTest {
    @Test
    fun silentCarFailsFastSoTheFallbackCanRun() {
        val server = ServerSocket(0)
        thread(isDaemon = true) { runCatching { server.accept() } }
        val start = System.currentTimeMillis()
        assertFalse(CarHello.send("127.0.0.1", null, "io.github.fluxolo.rustaabridge", server.localPort))
        assertTrue("took ${System.currentTimeMillis() - start} ms", System.currentTimeMillis() - start < 8_000)
        server.close()
    }
}
