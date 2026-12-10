package dev.caraalink.aa

import dev.caraalink.nativebridge.NativeBridge
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Headless JNI integration tests for AA resolution selection, margin auto-crop geometry,
 * and service discovery description in Rust (`aa-proto::service_discovery`).
 */
class AaServiceDiscoveryTest {

    private fun resolve(
        carWidth: Int,
        carHeight: Int,
        downscale720p: Boolean = false,
        autoCrop: Boolean = true,
        phoneMediaAudio: Boolean = false,
    ): JSONObject {
        val input = JSONObject().apply {
            put("carWidth", carWidth)
            put("carHeight", carHeight)
            put("downscale720p", downscale720p)
            put("autoCrop", autoCrop)
            put("fillModeIsFit", true)
            put("phoneMediaAudio", phoneMediaAudio)
        }
        return JSONObject(NativeBridge.resolveAaDiscoveryConfigJson(input.toString()))
    }

    @Test
    fun `this car (1920x720, 2point67-to-1) crops height off a 1920x1080 resolution`() {
        val cfg = resolve(carWidth = 1920, carHeight = 720)
        assertEquals(0, cfg.getInt("widthMargin"))
        assertEquals(360, cfg.getInt("heightMargin"))
    }

    @Test
    fun `a resolution wider than the car crops width instead`() {
        val cfg = resolve(carWidth = 720, carHeight = 720, downscale720p = true)
        assertEquals(560, cfg.getInt("widthMargin"))
        assertEquals(0, cfg.getInt("heightMargin"))
    }

    @Test
    fun `an exact aspect match needs no crop`() {
        val cfg = resolve(carWidth = 1280, carHeight = 720, downscale720p = true)
        assertEquals(0, cfg.getInt("widthMargin"))
        assertEquals(0, cfg.getInt("heightMargin"))
    }

    @Test
    fun `phone-plays-audio mode sets phoneMediaAudio and describes audio as phone`() {
        val cfg = resolve(carWidth = 1920, carHeight = 720, phoneMediaAudio = true)
        assertTrue(cfg.getBoolean("phoneMediaAudio"))
        val desc = AaServiceDiscovery.describe(AaServiceDiscovery.Config(phoneMediaAudio = true))
        assertTrue(desc.contains("audio=phone"))
    }

    @Test
    fun `unknown car dimensions (no car connected yet) means no crop`() {
        val cfg = resolve(carWidth = 0, carHeight = 0)
        assertEquals(0, cfg.getInt("widthMargin"))
        assertEquals(0, cfg.getInt("heightMargin"))
    }
}
