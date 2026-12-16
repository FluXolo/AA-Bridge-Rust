package dev.caraalink.wireless

import android.Manifest
import android.bluetooth.BluetoothDevice
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import dev.caraalink.connection.CarLink
import dev.caraalink.connection.ConnectionStateHolder
import dev.caraalink.diagnostics.DiagnosticLogger
import dev.caraalink.service.UsbLinkForegroundService
import dev.caraalink.settings.AppSettings

/**
 * Opt-in receiver for [BluetoothDevice.ACTION_ACL_CONNECTED].
 * When enabled in Settings and matched against the driver's paired car Bluetooth MAC address,
 * automatically starts the configured wireless bridge (QDLink 2.4 GHz Wi-Fi or CarbitLink P2P)
 * and prepares Android Auto via Shizuku if enabled.
 */
class BluetoothAutoConnectReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != BluetoothDevice.ACTION_ACL_CONNECTED) return
        if (!AppSettings.btAutoConnectEnabled(context)) return
        val targetAddr = AppSettings.btAutoConnectAddress(context) ?: return

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S &&
            context.checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) != PackageManager.PERMISSION_GRANTED
        ) {
            return
        }

        @Suppress("DEPRECATION")
        val device = intent.getParcelableExtra<BluetoothDevice>(BluetoothDevice.EXTRA_DEVICE) ?: return
        val addr = runCatching { device.address }.getOrNull() ?: return
        if (!addr.equals(targetAddr, ignoreCase = true)) return

        val snap = ConnectionStateHolder.snapshot
        if (snap.link == CarLink.CABLE) {
            Log.i(TAG, "BT car $addr connected, skipping wireless because USB cable is active")
            return
        }

        val role = AppSettings.deviceRole(context)
        val logger = DiagnosticLogger(context, "bt-auto")
        logger.log("BT ACL_CONNECTED matched car $addr -> role=$role")

        val action = when {
            role == AppSettings.DeviceRole.POCKET_PHONE ->
                UsbLinkForegroundService.ACTION_START_POCKET_RELAY
            AppSettings.wirelessMode(context) == AppSettings.WirelessMode.QDLINK_WIFI ->
                UsbLinkForegroundService.ACTION_START_WIRELESS_QD
            else -> UsbLinkForegroundService.ACTION_START_WIRELESS
        }
        val svc = Intent(context, UsbLinkForegroundService::class.java).setAction(action)
        runCatching { context.startForegroundService(svc) }
            .onFailure { logger.log("startForegroundService failed: $it") }
    }

    companion object {
        private const val TAG = "BtAutoConnect"
    }
}
