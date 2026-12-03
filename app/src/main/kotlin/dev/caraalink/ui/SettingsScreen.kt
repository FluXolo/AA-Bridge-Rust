package dev.caraalink.ui

import android.content.Intent
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.Switch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import androidx.compose.runtime.DisposableEffect
import dev.caraalink.aa.HeadUnitAutoStart
import rikka.shizuku.Shizuku
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import dev.caraalink.settings.AppSettings
import dev.caraalink.ui.theme.Dash
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.sp
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.material3.LocalTextStyle
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDirection
import androidx.compose.ui.unit.LayoutDirection
import dev.caraalink.R
import dev.caraalink.settings.SettingsActivity

/** Page with a back arrow and a title; Settings, Help and About share it. */
@Composable
fun SubScreen(title: String, onBack: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Surface(Modifier.fillMaxSize().dashGlow(Dash.GlowIdle), color = Color.Transparent, contentColor = Dash.Text) {
        Column(Modifier.fillMaxSize().systemBarsPadding()) {
            Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp, bottom = 12.dp)) {
                MorphBox(onBack, Dash.Tile, Modifier.size(48.dp), rest = 24.dp, pressed = 12.dp) {
                    Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = null, tint = Dash.Text)
                }
                Spacer(Modifier.height(16.dp))
                Text(title, color = Dash.Text, fontSize = 34.sp, fontWeight = FontWeight.ExtraBold, modifier = Modifier.padding(horizontal = 8.dp))
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), content = content)
        }
    }
}

@Composable
fun SettingsScreen(onBack: () -> Unit, onHelp: () -> Unit, onAbout: () -> Unit) {
    val context = LocalContext.current
    SubScreen(stringResource(R.string.settings), onBack) {
        WirelessCarRow()
        ShizukuRow()
        DrivingLockRow()
        UpdateRow()
        DashGroup {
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

/**
 * Auto-start for Android Auto's head unit server through Shizuku. Off by
 * default. Turning it on asks for Shizuku's permission, and the row says
 * what's still missing.
 */
@Composable
private fun ShizukuRow() {
    val context = LocalContext.current
    var on by remember { mutableStateOf(AppSettings.shizukuAutoStart(context)) }
    var status by remember { mutableStateOf(HeadUnitAutoStart.status(context)) }
    DisposableEffect(Unit) {
        val refresh = { status = HeadUnitAutoStart.status(context) }
        val onResult = Shizuku.OnRequestPermissionResultListener { code, _ ->
            if (code == HeadUnitAutoStart.PERMISSION_REQUEST_CODE) refresh()
        }
        val onBinder = Shizuku.OnBinderReceivedListener { refresh() }
        val onDead = Shizuku.OnBinderDeadListener { refresh() }
        Shizuku.addRequestPermissionResultListener(onResult)
        Shizuku.addBinderReceivedListenerSticky(onBinder)
        Shizuku.addBinderDeadListener(onDead)
        onDispose {
            Shizuku.removeRequestPermissionResultListener(onResult)
            Shizuku.removeBinderReceivedListener(onBinder)
            Shizuku.removeBinderDeadListener(onDead)
        }
    }
    val toggle = { value: Boolean ->
        AppSettings.setShizukuAutoStart(context, value)
        on = value
        if (value) HeadUnitAutoStart.requestPermission()
        status = HeadUnitAutoStart.status(context)
    }
    val supporting = when (status) {
        HeadUnitAutoStart.Status.OFF -> R.string.shizuku_status_off
        HeadUnitAutoStart.Status.NO_ANDROID_AUTO -> R.string.shizuku_status_no_aa
        HeadUnitAutoStart.Status.SHIZUKU_NOT_RUNNING -> R.string.shizuku_status_not_running
        HeadUnitAutoStart.Status.SHIZUKU_TOO_OLD -> R.string.shizuku_status_too_old
        HeadUnitAutoStart.Status.NEEDS_PERMISSION -> R.string.shizuku_status_needs_permission
        HeadUnitAutoStart.Status.READY -> R.string.shizuku_status_ready
    }
    DashGroup {
        ListItem(
            colors = ListItemDefaults.colors(containerColor = Color.Transparent),
            headlineContent = { Text(stringResource(R.string.shizuku_autostart), style = MaterialTheme.typography.bodyLarge) },
            supportingContent = { Text(stringResource(supporting), color = Dash.Muted) },
            leadingContent = { Icon(rememberVectorPainter(Icons.Rounded.Refresh), contentDescription = null, tint = MaterialTheme.colorScheme.primary) },
            trailingContent = { Switch(checked = on, onCheckedChange = toggle) },
            modifier = Modifier.clickable {
                // Tapping the row while it's on and waiting for permission asks again.
                if (on && status == HeadUnitAutoStart.Status.NEEDS_PERMISSION) {
                    HeadUnitAutoStart.requestPermission()
                } else {
                    toggle(!on)
                }
            },
        )
    }
}

/**
 * Check this fork's GitHub releases and install a newer build: silently through
 * Shizuku when it's set up, else through Android's update prompt.
 */
@Composable
private fun UpdateRow() {
    val context = LocalContext.current
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val current = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull() ?: "?"
    }
    var state by remember { mutableStateOf(context.getString(R.string.update_tap_to_check, current)) }
    var busy by remember { mutableStateOf(false) }
    var found by remember { mutableStateOf<dev.caraalink.update.Updater.Release?>(null) }
    val log = remember { dev.caraalink.diagnostics.DiagnosticLogger(context, "updater") }
    val onTap: () -> Unit = onTap@{
        if (busy) return@onTap
        busy = true
        val release = found
        scope.launch {
            try {
                if (release == null) {
                    state = context.getString(R.string.update_checking)
                    val latest = withContext(Dispatchers.IO) { dev.caraalink.update.Updater.latest() }
                    log.log("latest release ${latest.tag}, installed $current")
                    if (dev.caraalink.update.Updater.isNewer(latest.tag, current)) {
                        found = latest
                        state = context.getString(R.string.update_available, latest.tag)
                    } else {
                        state = context.getString(R.string.update_up_to_date, current)
                    }
                } else {
                    state = context.getString(R.string.update_downloading, 0)
                    val result = withContext(Dispatchers.IO) {
                        val apk = dev.caraalink.update.Updater.download(context, release) { pct ->
                            scope.launch { state = context.getString(R.string.update_downloading, pct) }
                        }
                        withContext(Dispatchers.Main) { state = context.getString(R.string.update_installing) }
                        dev.caraalink.update.Updater.install(context, apk, log)
                    }
                    log.log("install: $result")
                    state = context.getString(R.string.update_result, result)
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e // left the Settings screen
            } catch (e: Exception) {
                log.log("update failed: $e")
                state = context.getString(R.string.update_failed, e.message ?: e.toString())
            } finally {
                busy = false
            }
        }
    }
    DashGroup {
        SettingsRow(rememberVectorPainter(Icons.Rounded.Refresh), stringResource(R.string.update_title), state, onClick = onTap)
    }
}

/** GPS speed decides when Android Auto locks typing; off never locks it. */
@Composable
private fun DrivingLockRow() {
    val context = LocalContext.current
    var on by remember { mutableStateOf(AppSettings.gpsDrivingLock(context)) }
    val granted = context.checkSelfPermission(android.Manifest.permission.ACCESS_FINE_LOCATION) ==
        android.content.pm.PackageManager.PERMISSION_GRANTED
    val toggle = { value: Boolean -> AppSettings.setGpsDrivingLock(context, value); on = value }
    val supporting = when {
        !on -> R.string.driving_lock_off
        !granted -> R.string.driving_lock_no_permission
        else -> R.string.driving_lock_on
    }
    DashGroup {
        ListItem(
            colors = ListItemDefaults.colors(containerColor = Color.Transparent),
            headlineContent = { Text(stringResource(R.string.driving_lock), style = MaterialTheme.typography.bodyLarge) },
            supportingContent = { Text(stringResource(supporting), color = Dash.Muted) },
            leadingContent = { Icon(painterResource(R.drawable.ic_car), contentDescription = null, tint = MaterialTheme.colorScheme.primary) },
            trailingContent = { Switch(checked = on, onCheckedChange = toggle) },
            modifier = Modifier.clickable { toggle(!on) },
        )
    }
}

/** A dashboard tile holding a few rows. */
@Composable
private fun DashGroup(content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(28.dp)
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp).clip(shape).background(Dash.Tile).padding(vertical = 6.dp),
        content = content,
    )
}

@Composable
private fun SettingsRow(icon: Painter, label: String, supporting: String? = null, onClick: () -> Unit) {
    // Each label reads in its own script's direction (the support row is Arabic on every phone) but stays on the list's side.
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
