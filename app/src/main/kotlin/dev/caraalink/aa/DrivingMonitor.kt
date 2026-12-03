package dev.caraalink.aa

import android.content.Context
import android.location.Location
import android.location.LocationManager
import android.os.SystemClock
import dev.caraalink.settings.AppSettings

/**
 * Whether the car is moving, from the phone's GPS speed. Pure logic with the
 * clock passed in, so it's unit-tested.
 *
 * - Two good fixes in a row at [START_MPS] or more: moving. One stray fix isn't enough.
 * - Below [STOP_MPS] for [STOP_AFTER_MS]: stopped.
 * - GPS lost while moving: still moving for [LOST_AFTER_MS], so a tunnel doesn't unlock anything.
 * - No GPS for longer than that, or never any: not moving, so the lock is off.
 */
class DrivingState {
    private var moving = false
    private var fastFixes = 0
    private var slowSince = -1L
    private var lastFixAt = -1L
    private var speed = 0f

    @Synchronized
    fun onFix(speedMps: Float, accuracyM: Float, now: Long) {
        if (accuracyM > MAX_ACCURACY_M || speedMps < 0f || speedMps.isNaN()) return
        lastFixAt = now
        speed = speedMps
        fastFixes = if (speedMps >= START_MPS) fastFixes + 1 else 0
        if (fastFixes >= 2) moving = true
        if (speedMps >= STOP_MPS) {
            slowSince = -1L
        } else {
            if (slowSince < 0) slowSince = now
            if (now - slowSince >= STOP_AFTER_MS) moving = false
        }
    }

    /** Speed in m/s while moving; null when stopped or GPS is gone. */
    @Synchronized
    fun movingSpeed(now: Long): Float? {
        if (moving && now - lastFixAt > LOST_AFTER_MS) {
            moving = false
            fastFixes = 0
            slowSince = -1L
        }
        return if (moving) speed else null
    }

    companion object {
        const val START_MPS = 2.8f // 10 km/h
        const val STOP_MPS = 1.0f
        const val STOP_AFTER_MS = 3_000L
        const val LOST_AFTER_MS = 120_000L
        const val MAX_ACCURACY_M = 50f
    }
}

/** The live [DrivingState], fed by CarFeatures' location updates while a car is connected. */
object DrivingMonitor {
    private val state = DrivingState()

    fun onLocation(loc: Location) {
        // Network positions carry no real speed.
        if (loc.provider != LocationManager.GPS_PROVIDER || !loc.hasSpeed() || !loc.hasAccuracy()) return
        state.onFix(loc.speed, loc.accuracy, SystemClock.elapsedRealtime())
    }

    /** Speed in m/s to report to Android Auto, or null to report a parked car (stopped, no GPS, or the setting is off). */
    fun movingSpeed(context: Context): Float? =
        if (AppSettings.gpsDrivingLock(context)) state.movingSpeed(SystemClock.elapsedRealtime()) else null
}
