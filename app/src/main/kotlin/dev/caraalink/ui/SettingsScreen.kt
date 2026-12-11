package dev.caraalink.ui

import android.app.AlertDialog
import android.content.Intent
import android.widget.EditText
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import dev.caraalink.R
import dev.caraalink.aa.HeadUnitAutoStart
import dev.caraalink.settings.AppSettings
import dev.caraalink.settings.SettingsActivity
import dev.caraalink.ui.theme.Dash
import dev.caraalink.update.UpdateChecker
import rikka.shizuku.Shizuku

/** Page with a back arrow and a title; Settings, Help and About share it. */
@Composable
fun SubScreen(title: String, onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Surface(Modifier.fillMaxSize().dashGlow(Dash.GlowIdle), color = Color.Transparent, contentColor = Dash.Text) {
        Column(Modifier.fillMaxSize().systemBarsPadding()) {
            Row(Modifier.padding(horizontal = 8.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = null, tint = Dash.Teal) }
                Spacer(Modifier.width(2.dp))
                Text(title.uppercase(), color = Dash.Teal, fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 1.5.sp)
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), content = content)
        }
    }
}

@Composable
fun SettingsScreen(onBack: () -> Unit, onHelp: () -> Unit, onAbout: () -> Unit) {
    val context = LocalContext.current
    var shizukuEnabled by remember { mutableStateOf(AppSettings.shizukuAutoStart(context)) }
    var autoMinimize by remember { mutableStateOf(AppSettings.autoMinimizeOnStream(context)) }
    var startupMsg by remember { mutableStateOf(AppSettings.carStartupMessage(context)) }
    var statusTick by remember { mutableIntStateOf(0) }

    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, ev ->
            if (ev == Lifecycle.Event.ON_RESUME) statusTick++
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        val listener = Shizuku.OnRequestPermissionResultListener { _, _ -> statusTick++ }
        runCatching { Shizuku.addRequestPermissionResultListener(listener) }
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            runCatching { Shizuku.removeRequestPermissionResultListener(listener) }
        }
    }

    val shizukuStatus = remember(shizukuEnabled, statusTick) { HeadUnitAutoStart.status(context) }
    val shizukuSummary = when (shizukuStatus) {
        HeadUnitAutoStart.Status.OFF -> stringResource(R.string.settings_shizuku_off)
        HeadUnitAutoStart.Status.READY -> stringResource(R.string.settings_shizuku_ready)
        HeadUnitAutoStart.Status.NEEDS_PERMISSION -> stringResource(R.string.settings_shizuku_needs_perm)
        HeadUnitAutoStart.Status.SHIZUKU_NOT_RUNNING -> stringResource(R.string.settings_shizuku_not_running)
        HeadUnitAutoStart.Status.SHIZUKU_TOO_OLD -> stringResource(R.string.settings_shizuku_too_old)
        HeadUnitAutoStart.Status.NO_ANDROID_AUTO -> stringResource(R.string.settings_shizuku_no_aa)
    }

    SubScreen(stringResource(R.string.settings), onBack) {
        WirelessCarRow()
        DashGroup {
            SettingsSwitchRow(
                icon = painterResource(R.drawable.ic_server),
                label = stringResource(R.string.settings_shizuku_title),
                supporting = shizukuSummary,
                checked = shizukuEnabled,
                onCheckedChange = { on ->
                    AppSettings.setShizukuAutoStart(context, on)
                    shizukuEnabled = on
                    if (on) HeadUnitAutoStart.requestPermission()
                    statusTick++
                },
                onRowClick = {
                    if (shizukuStatus == HeadUnitAutoStart.Status.NEEDS_PERMISSION) {
                        HeadUnitAutoStart.requestPermission()
                        statusTick++
                    } else {
                        val next = !shizukuEnabled
                        AppSettings.setShizukuAutoStart(context, next)
                        shizukuEnabled = next
                        if (next) HeadUnitAutoStart.requestPermission()
                        statusTick++
                    }
                },
            )
            SettingsSwitchRow(
                icon = painterResource(R.drawable.ic_devices),
                label = stringResource(R.string.settings_auto_minimize),
                supporting = stringResource(R.string.settings_auto_minimize_summary),
                checked = autoMinimize,
                onCheckedChange = { on ->
                    AppSettings.setAutoMinimizeOnStream(context, on)
                    autoMinimize = on
                },
                onRowClick = {
                    val next = !autoMinimize
                    AppSettings.setAutoMinimizeOnStream(context, next)
                    autoMinimize = next
                },
            )
            SettingsRow(
                icon = rememberVectorPainter(Icons.Rounded.Edit),
                label = stringResource(R.string.settings_startup_message),
                supporting = startupMsg.trim().ifEmpty { stringResource(R.string.settings_startup_message_empty) },
            ) {
                val input = EditText(context).apply {
                    setText(startupMsg)
                    hint = context.getString(R.string.settings_startup_message_hint)
                }
                AlertDialog.Builder(context)
                    .setTitle(R.string.settings_startup_message)
                    .setView(input)
                    .setPositiveButton(R.string.save) { _, _ ->
                        val v = input.text.toString().trim()
                        AppSettings.setCarStartupMessage(context, v)
                        startupMsg = v
                    }
                    .setNeutralButton(R.string.clear) { _, _ ->
                        AppSettings.setCarStartupMessage(context, "")
                        startupMsg = ""
                    }
                    .setNegativeButton(R.string.cancel, null)
                    .show()
            }
        }
        DashGroup {
            SettingsRow(rememberVectorPainter(Icons.Rounded.Refresh), stringResource(R.string.settings_updates)) {
                UpdateChecker.checkNow(context, manual = true)
            }
            SettingsRow(painterResource(R.drawable.ic_help), stringResource(R.string.help), onClick = onHelp)
            SettingsRow(rememberVectorPainter(Icons.Rounded.Info), stringResource(R.string.settings_about), onClick = onAbout)
            SettingsRow(painterResource(R.drawable.ic_tune), stringResource(R.string.settings_advanced)) {
                context.startActivity(Intent(context, SettingsActivity::class.java))
            }
        }
        Byline(Modifier.padding(horizontal = 24.dp, vertical = 16.dp))
    }
}

/** The remembered car, with Forget; hidden when there is none. */
@Composable
private fun WirelessCarRow() {
    val context = LocalContext.current
    var car by remember { mutableStateOf(AppSettings.wirelessCar(context)) }
    val name = car?.name ?: return
    DashGroup {
        ListItem(
            colors = ListItemDefaults.colors(containerColor = Color.Transparent),
            headlineContent = { Text(stringResource(R.string.settings_wireless_car), style = MaterialTheme.typography.bodyLarge) },
            supportingContent = { Text(name) },
            leadingContent = { Icon(painterResource(R.drawable.ic_car), contentDescription = null, tint = MaterialTheme.colorScheme.primary) },
            trailingContent = {
                TextButton(onClick = {
                    AppSettings.setWirelessCar(context, null)
                    car = null
                }) { Text(stringResource(R.string.settings_forget), fontWeight = FontWeight.Bold) }
            },
        )
    }
}

/** A dashboard tile holding a few rows. */
@Composable
private fun DashGroup(content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(18.dp)
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp).clip(shape).background(Dash.Tile).border(1.dp, Dash.TileBorder, shape),
        content = content,
    )
}

@Composable
private fun SettingsRow(icon: Painter, label: String, supporting: String? = null, onClick: () -> Unit) {
    val side = if (LocalLayoutDirection.current == LayoutDirection.Ltr) TextAlign.Left else TextAlign.Right
    val own = TextStyle(textDirection = TextDirection.Content, textAlign = side)
    ListItem(
        headlineContent = { Text(label, style = MaterialTheme.typography.bodyLarge.merge(own)) },
        supportingContent = supporting?.let { { Text(it, color = Dash.Muted, style = LocalTextStyle.current.merge(own)) } },
        leadingContent = { Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier.clickable(onClick = onClick),
    )
}

@Composable
private fun SettingsSwitchRow(
    icon: Painter,
    label: String,
    supporting: String?,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    onRowClick: () -> Unit,
) {
    val side = if (LocalLayoutDirection.current == LayoutDirection.Ltr) TextAlign.Left else TextAlign.Right
    val own = TextStyle(textDirection = TextDirection.Content, textAlign = side)
    ListItem(
        headlineContent = { Text(label, style = MaterialTheme.typography.bodyLarge.merge(own)) },
        supportingContent = supporting?.let { { Text(it, color = Dash.Muted, style = LocalTextStyle.current.merge(own)) } },
        leadingContent = { Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary) },
        trailingContent = { Switch(checked = checked, onCheckedChange = onCheckedChange) },
        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
        modifier = Modifier.clickable(onClick = onRowClick),
    )
}
