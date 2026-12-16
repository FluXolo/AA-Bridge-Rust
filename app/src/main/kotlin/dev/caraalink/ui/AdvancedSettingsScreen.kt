package dev.caraalink.ui

import android.app.AlertDialog
import android.content.Intent
import android.widget.Toast
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.caraalink.R
import dev.caraalink.aa.AaReconnectBus
import dev.caraalink.settings.AppSettings
import dev.caraalink.settings.SettingsActivity
import dev.caraalink.ui.theme.Dash

@Composable
fun AdvancedSettingsScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    var passthrough by remember { mutableStateOf(AppSettings.videoPassthrough(context)) }
    var targetFps by remember { mutableIntStateOf(AppSettings.frameRate(context)) }
    var adaptiveBitrate by remember { mutableStateOf(AppSettings.adaptiveBitrate(context)) }
    var h264High by remember { mutableStateOf(AppSettings.h264HighProfile(context)) }
    var autoProfile by remember { mutableStateOf(AppSettings.autoApplyCarProfile(context)) }
    var wirelessMode by remember { mutableStateOf(AppSettings.wirelessMode(context)) }

    val fpsLabel = when (targetFps) {
        24 -> "24 fps"
        30 -> "30 fps"
        60 -> "60 fps"
        else -> stringResource(R.string.adv_fps_match_car)
    }
    val wirelessLabel = if (wirelessMode == AppSettings.WirelessMode.QDLINK_WIFI) {
        stringResource(R.string.wireless_mode_qdlink)
    } else {
        stringResource(R.string.wireless_mode_carbitlink)
    }

    SubScreen(stringResource(R.string.adv_title), onBack) {
        Text(
            stringResource(R.string.adv_banner_note),
            color = Dash.Amber,
            fontSize = 12.sp,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp),
        )
        DashGroup {
            SettingsSwitchRow(
                icon = painterResource(R.drawable.ic_devices),
                label = stringResource(R.string.adv_passthrough_title),
                supporting = stringResource(R.string.adv_passthrough_summary),
                checked = passthrough,
                onCheckedChange = { on ->
                    AppSettings.setVideoPassthrough(context, on)
                    passthrough = on
                    AaReconnectBus.onVideoSettingsChanged?.invoke()
                },
                onRowClick = {
                    val next = !passthrough
                    AppSettings.setVideoPassthrough(context, next)
                    passthrough = next
                    AaReconnectBus.onVideoSettingsChanged?.invoke()
                },
            )
            SettingsRow(
                icon = painterResource(R.drawable.ic_tune),
                label = stringResource(R.string.adv_fps_title),
                supporting = fpsLabel,
            ) {
                val values = arrayOf(0, 30, 60)
                val labels = arrayOf(
                    context.getString(R.string.adv_fps_match_car),
                    "30 fps",
                    "60 fps",
                )
                AlertDialog.Builder(context)
                    .setTitle(R.string.adv_fps_title)
                    .setSingleChoiceItems(labels, values.indexOf(targetFps).coerceAtLeast(0)) { d, which ->
                        val picked = values[which]
                        AppSettings.setFrameRate(context, picked)
                        targetFps = picked
                        AaReconnectBus.onVideoSettingsChanged?.invoke()
                        d.dismiss()
                    }
                    .setNegativeButton(R.string.cancel, null)
                    .show()
            }
            SettingsSwitchRow(
                icon = painterResource(R.drawable.ic_wifi),
                label = stringResource(R.string.settings_adaptive_bitrate_title),
                supporting = stringResource(R.string.settings_adaptive_bitrate_summary),
                checked = adaptiveBitrate,
                onCheckedChange = { on ->
                    AppSettings.setAdaptiveBitrate(context, on)
                    adaptiveBitrate = on
                },
                onRowClick = {
                    val next = !adaptiveBitrate
                    AppSettings.setAdaptiveBitrate(context, next)
                    adaptiveBitrate = next
                },
            )
            SettingsSwitchRow(
                icon = painterResource(R.drawable.ic_devices),
                label = stringResource(R.string.settings_h264_high_title),
                supporting = stringResource(R.string.settings_h264_high_summary),
                checked = h264High,
                onCheckedChange = { on ->
                    AppSettings.setH264HighProfile(context, on)
                    h264High = on
                },
                onRowClick = {
                    val next = !h264High
                    AppSettings.setH264HighProfile(context, next)
                    h264High = next
                },
            )
            SettingsSwitchRow(
                icon = painterResource(R.drawable.ic_car),
                label = stringResource(R.string.settings_auto_profile_title),
                supporting = stringResource(R.string.settings_auto_profile_summary),
                checked = autoProfile,
                onCheckedChange = { on ->
                    AppSettings.setAutoApplyCarProfile(context, on)
                    autoProfile = on
                },
                onRowClick = {
                    val next = !autoProfile
                    AppSettings.setAutoApplyCarProfile(context, next)
                    autoProfile = next
                },
            )
        }
        DashGroup {
            SettingsRow(
                icon = painterResource(R.drawable.ic_wifi),
                label = stringResource(R.string.settings_wireless_mode_title),
                supporting = wirelessLabel,
            ) {
                val modes = AppSettings.WirelessMode.entries
                val labels = arrayOf(
                    context.getString(R.string.wireless_mode_carbitlink),
                    context.getString(R.string.wireless_mode_qdlink),
                )
                val orderedModes = listOf(AppSettings.WirelessMode.CARBITLINK_P2P, AppSettings.WirelessMode.QDLINK_WIFI)
                AlertDialog.Builder(context)
                    .setTitle(R.string.settings_wireless_mode_title)
                    .setSingleChoiceItems(labels, orderedModes.indexOf(wirelessMode).coerceAtLeast(0)) { d, which ->
                        val picked = orderedModes[which]
                        AppSettings.setWirelessMode(context, picked)
                        wirelessMode = picked
                        d.dismiss()
                    }
                    .setNegativeButton(R.string.cancel, null)
                    .show()
            }
            SettingsRow(
                icon = painterResource(R.drawable.ic_tune),
                label = stringResource(R.string.adv_expert_prefs_title),
                supporting = stringResource(R.string.adv_expert_prefs_summary),
            ) {
                context.startActivity(Intent(context, SettingsActivity::class.java))
            }
            SettingsRow(
                icon = rememberVectorPainter(Icons.Rounded.Refresh),
                label = stringResource(R.string.adv_reset_title),
                supporting = stringResource(R.string.adv_reset_summary),
            ) {
                AlertDialog.Builder(context)
                    .setTitle(R.string.adv_reset_confirm_title)
                    .setMessage(R.string.adv_reset_confirm_body)
                    .setPositiveButton(R.string.adv_reset_action) { _, _ ->
                        AppSettings.resetAdvancedToDefaults(context)
                        passthrough = AppSettings.videoPassthrough(context)
                        targetFps = AppSettings.frameRate(context)
                        adaptiveBitrate = AppSettings.adaptiveBitrate(context)
                        h264High = AppSettings.h264HighProfile(context)
                        autoProfile = AppSettings.autoApplyCarProfile(context)
                        wirelessMode = AppSettings.wirelessMode(context)
                        AaReconnectBus.onVideoSettingsChanged?.invoke()
                        Toast.makeText(context, context.getString(R.string.adv_reset_done), Toast.LENGTH_SHORT).show()
                    }
                    .setNegativeButton(R.string.cancel, null)
                    .show()
            }
        }
        Spacer(Modifier.height(16.dp))
    }
}
