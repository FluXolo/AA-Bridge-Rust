package dev.caraalink.usb

import android.content.Context
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.ParcelFileDescriptor
import android.util.Log

/**
 * Thin wrapper over [UsbManager.openAccessory] — opens the accessory descriptor
 * and transfers its native fd cleanly into Rust via [detachFd].
 */
class UsbAccessoryConnection private constructor(
    private val pfd: ParcelFileDescriptor,
    val accessory: UsbAccessory,
) : AutoCloseable {

    @Volatile
    private var detached = false

    /** Detaches ownership of the underlying native file descriptor so Rust can close it when done. */
    fun detachFd(): Int {
        check(!detached) { "USB accessory fd already detached" }
        detached = true
        return pfd.detachFd()
    }

    override fun close() {
        if (!detached) {
            runCatching { pfd.close() }
        }
    }

    companion object {
        private const val TAG = "UsbAccessoryConnection"

        fun open(context: Context, accessory: UsbAccessory): UsbAccessoryConnection? {
            val usbManager = context.getSystemService(Context.USB_SERVICE) as UsbManager
            val pfd = try {
                usbManager.openAccessory(accessory)
            } catch (e: Exception) {
                Log.w(TAG, "openAccessory threw -- treating as not attached", e)
                null
            } ?: return null
            return UsbAccessoryConnection(pfd, accessory)
        }
    }
}
