package dev.caraalink.support

import android.content.Context
import android.telephony.TelephonyManager
import dev.caraalink.nativebridge.NativeBridge

/** Where support goes, and when the monthly asks are due (rules evaluated in Rust). */
object SupportAsk {
    const val INSTAPAY_URL = "https://ipn.eg/S/alimorgangranite/instapay/0efSwz"
    const val PAYPAL_URL = "https://paypal.me/alimorgaan"
    const val INTERVAL_MS = 30L * 24 * 60 * 60 * 1000
    // Weekly on the car: drivers who never open the app only get asked there.
    const val CAR_PAGE_INTERVAL_MS = 7L * 24 * 60 * 60 * 1000

    val INSTAPAY_COLOR: Int = 0xFF552B78.toInt()
    val PAYPAL_GOLD: Int = 0xFFFFC439.toInt()

    fun inEgypt(simCountry: String?, networkCountry: String?, timeZoneId: String): Boolean =
        NativeBridge.supportInEgypt(simCountry, networkCountry, timeZoneId)

    fun inEgypt(context: Context): Boolean {
        val phone = context.getSystemService(TelephonyManager::class.java)
        return inEgypt(phone?.simCountryIso, phone?.networkCountryIso, java.util.TimeZone.getDefault().id)
    }

    fun isDue(helped: Boolean, supported: Boolean, lastShownAt: Long, now: Long, interval: Long = INTERVAL_MS): Boolean =
        NativeBridge.supportIsDue(helped, supported, lastShownAt, now, interval)
}
