package dev.caraalink.aa

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.location.Location
import android.location.LocationManager
import dev.caraalink.nativebridge.NativeBridge

/** Day/night for AA's night-mode sensor, delegating solar math to Rust `aa-proto`. */
object NightMode {

    /** Null when there's no location, so nothing is sent and AA keeps its own default. */
    fun current(context: Context): Boolean? =
        lastLocation(context)?.let { isNight(it.latitude, it.longitude, System.currentTimeMillis()) }

    private fun lastLocation(context: Context): Location? {
        if (context.checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) != PackageManager.PERMISSION_GRANTED) {
            return null
        }
        val lm = context.getSystemService(LocationManager::class.java)
        return try {
            lm.getProviders(true).mapNotNull { lm.getLastKnownLocation(it) }.maxByOrNull { it.time }
        } catch (e: SecurityException) {
            null
        }
    }

    /** Sun below the standard sunset altitude (-0.833°), calculated in Rust. */
    fun isNight(latitude: Double, longitude: Double, epochMillis: Long): Boolean =
        NativeBridge.isNightMode(latitude, longitude, epochMillis)
}
