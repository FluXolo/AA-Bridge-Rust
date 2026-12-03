package dev.caraalink.aa

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class DrivingStateTest {
    private fun driving() = DrivingState().apply {
        onFix(10f, 5f, 0)
        onFix(12f, 5f, 1_000)
    }

    @Test
    fun noGpsMeansNotMoving() = assertNull(DrivingState().movingSpeed(1_000))

    @Test
    fun movingAfterTwoFastFixes() {
        val s = DrivingState()
        s.onFix(10f, 5f, 0)
        assertNull(s.movingSpeed(0))
        s.onFix(12f, 5f, 1_000)
        assertEquals(12f, s.movingSpeed(1_000)!!, 0f)
    }

    @Test
    fun parkedJitterAndBadFixesDoNotLock() {
        val s = DrivingState()
        s.onFix(5f, 5f, 0)
        s.onFix(0.2f, 5f, 1_000)
        s.onFix(5f, 5f, 2_000)
        s.onFix(20f, 200f, 3_000)
        s.onFix(20f, 200f, 4_000)
        assertNull(s.movingSpeed(4_000))
    }

    @Test
    fun unlocksOnlyAfterStandingStill() {
        val s = driving()
        s.onFix(0f, 5f, 2_000)
        assertNotNull(s.movingSpeed(2_000))
        s.onFix(1.5f, 5f, 4_000) // creeping restarts the wait
        s.onFix(0f, 5f, 5_000)
        s.onFix(0f, 5f, 7_000)
        assertNotNull(s.movingSpeed(7_000))
        s.onFix(0f, 5f, 8_000)
        assertNull(s.movingSpeed(8_000))
    }

    @Test
    fun tunnelKeepsTheLockThenLongLossTurnsItOff() {
        val s = driving()
        assertNotNull(s.movingSpeed(100_000))
        assertNull(s.movingSpeed(1_000 + DrivingState.LOST_AFTER_MS + 1))
    }
}
