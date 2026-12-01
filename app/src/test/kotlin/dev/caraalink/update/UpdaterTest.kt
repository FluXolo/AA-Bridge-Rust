package dev.caraalink.update

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class UpdaterTest {
    @Test
    fun comparesVersionsByNumber() {
        assertTrue(Updater.isNewer("v1.7.02", "1.7.01"))
        assertTrue(Updater.isNewer("v1.8.0", "1.7.02"))
        assertTrue(Updater.isNewer("v1.10.0", "1.9.9"))
        assertTrue(Updater.isNewer("v2", "1.9.9"))
        assertFalse(Updater.isNewer("v1.7.02", "1.7.02"))
        assertFalse(Updater.isNewer("v1.7.01", "1.7.02"))
        assertFalse(Updater.isNewer("v1.7.0", "1.7"))
        assertFalse(Updater.isNewer("v1.6.0", "1.7.02"))
    }
}
