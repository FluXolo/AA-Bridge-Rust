package dev.caraalink.ui

import android.app.AlertDialog
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.provider.Settings
import android.widget.EditText
import android.widget.Toast
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.repeatOnLifecycle
import dev.caraalink.R
import dev.caraalink.aa.AndroidAutoServer
import dev.caraalink.aa.HeadUnitAutoStart
import dev.caraalink.connection.CarLink
import dev.caraalink.connection.ConnectionSnapshot
import dev.caraalink.connection.ConnectionStateHolder
import dev.caraalink.connection.WirelessPhase
import dev.caraalink.diagnostics.DiagnosticLogger
import dev.caraalink.diagnostics.PerfStats
import dev.caraalink.service.UsbLinkForegroundService
import dev.caraalink.settings.AppSettings
import dev.caraalink.settings.CarProfiles
import dev.caraalink.ui.theme.Dash
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import rikka.shizuku.Shizuku

private const val SERVER_POLL_MS = 2_000L

/** True while the screen is resumed: polls the head unit server every 2 s. */
@Composable
fun rememberServerRunning(): Boolean {
    var running by remember { mutableStateOf(false) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                running = withContext(Dispatchers.IO) { AndroidAutoServer.isRunning() }
                delay(SERVER_POLL_MS)
            }
        }
    }
    return running
}

@Composable
private fun rememberConnection(): ConnectionSnapshot {
    var snapshot by remember { mutableStateOf(ConnectionStateHolder.snapshot) }
    DisposableEffect(Unit) {
        val main = Handler(Looper.getMainLooper())
        val listener: (ConnectionSnapshot) -> Unit = { s -> main.post { snapshot = s } }
        ConnectionStateHolder.addListener(listener)
        onDispose { ConnectionStateHolder.removeListener(listener) }
    }
    return snapshot
}

/** The wordmark on screens without the settings gear. */
@Composable
fun BrandBar(modifier: Modifier = Modifier) {
    Column(modifier.padding(horizontal = 24.dp, vertical = 18.dp)) {
        Text(
            stringResource(R.string.app_name).uppercase(),
            color = Dash.Teal,
            fontSize = 13.sp,
            fontWeight = FontWeight.ExtraBold,
            letterSpacing = 1.5.sp,
        )
        Byline()
    }
}

/** Starts the wireless search: the remembered car, or [address] when the driver picked one. */
fun startWireless(context: Context, address: String? = null, name: String? = null) {
    val intent = Intent(context, UsbLinkForegroundService::class.java).setAction(UsbLinkForegroundService.ACTION_START_WIRELESS)
    if (address != null) intent.putExtra(UsbLinkForegroundService.EXTRA_CAR_ADDRESS, address).putExtra(UsbLinkForegroundService.EXTRA_CAR_NAME, name)
    context.startForegroundService(intent)
}

/** Starts native QDLink wireless UDP 18463 listener (works over 2.4 GHz Hotspot / Car Wi-Fi). */
fun startWirelessQd(context: Context) {
    val intent = Intent(context, UsbLinkForegroundService::class.java)
        .setAction(UsbLinkForegroundService.ACTION_START_WIRELESS_QD)
    context.startForegroundService(intent)
}

fun openHotspotSettings(context: Context) {
    val tether = Intent().apply {
        component = ComponentName("com.android.settings", "com.android.settings.TetherSettings")
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    runCatching { context.startActivity(tether) }.onFailure {
        runCatching {
            context.startActivity(Intent(Settings.ACTION_WIRELESS_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }
}

fun openBatteryOptimizationSettings(context: Context) {
    val req = Intent(
        Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
        Uri.parse("package:${context.packageName}"),
    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    runCatching { context.startActivity(req) }.onFailure {
        runCatching {
            context.startActivity(
                Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }
    }
}

private fun retryWireless(context: Context, connection: ConnectionSnapshot) {
    if (connection.wirelessProtocol?.startsWith("QDLink") == true) {
        startWirelessQd(context)
        return
    }
    val car = carToRetry(connection, AppSettings.wirelessCar(context))
    startWireless(context, car?.address, car?.name)
}

private fun stopLink(context: Context) {
    context.startService(Intent(context, UsbLinkForegroundService::class.java).setAction(UsbLinkForegroundService.ACTION_STOP))
}

@Composable
fun HomeScreen(onOpenSettings: () -> Unit, onOpenNearby: () -> Unit, onOpenRelay: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val serverRunning = rememberServerRunning()
    val connection = rememberConnection()
    val carConnected = connection.phase.isCarConnected()
    val isQdWifi = connection.wirelessProtocol?.startsWith("QDLink") == true
    val state = homeState(serverRunning, carConnected, connection.wireless)
    val searchName = carToRetry(connection, AppSettings.wirelessCar(context))?.name
    val carName = connection.carName ?: searchName ?: stringResource(R.string.state_connected)
    val alert = state == HomeState.NEEDS_TAP || state == HomeState.NOT_FOUND || state == HomeState.WIFI_OFF

    var deviceRole by remember { mutableStateOf(AppSettings.deviceRole(context)) }
    var relayState by remember { mutableStateOf(dev.caraalink.relay.RelayStateHolder.state) }
    var shizukuTick by remember { mutableIntStateOf(0) }
    var ignoringBattery by remember { mutableStateOf(true) }
    var liveStats by remember { mutableStateOf("") }
    val showStats = carConnected && AppSettings.showHomeLiveStats(context)

    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, ev ->
            if (ev == Lifecycle.Event.ON_RESUME) {
                shizukuTick++
                deviceRole = AppSettings.deviceRole(context)
                val pm = context.getSystemService(PowerManager::class.java)
                ignoringBattery = pm?.isIgnoringBatteryOptimizations(context.packageName) ?: true
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        val permListener = Shizuku.OnRequestPermissionResultListener { _, _ -> shizukuTick++ }
        runCatching { Shizuku.addRequestPermissionResultListener(permListener) }
        val relayListener: (dev.caraalink.relay.RelayUiState) -> Unit = { relayState = it }
        dev.caraalink.relay.RelayStateHolder.addListener(relayListener)
        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            runCatching { Shizuku.removeRequestPermissionResultListener(permListener) }
            dev.caraalink.relay.RelayStateHolder.removeListener(relayListener)
        }
    }
    LaunchedEffect(showStats) {
        if (!showStats) {
            liveStats = ""
        } else {
            while (true) {
                liveStats = PerfStats.summary()
                delay(1_000L)
            }
        }
    }
    val shizukuStatus = remember(shizukuTick) { HeadUnitAutoStart.status(context) }

    Column(
        Modifier
            .fillMaxSize()
            .dashGlow(
                when {
                    alert -> Dash.GlowAmber
                    state == HomeState.READY -> Dash.GlowIdle
                    else -> Dash.GlowTeal
                },
            )
            .systemBarsPadding(),
    ) {
        DashTopBar(onOpenSettings)
        if (deviceRole != AppSettings.DeviceRole.CAR_DONGLE) {
            ShizukuStatusCard(
                status = shizukuStatus,
                onClick = {
                    when (shizukuStatus) {
                        HeadUnitAutoStart.Status.OFF -> {
                            AppSettings.setShizukuAutoStart(context, true)
                            HeadUnitAutoStart.requestPermission()
                            shizukuTick++
                        }
                        HeadUnitAutoStart.Status.NEEDS_PERMISSION -> {
                            HeadUnitAutoStart.requestPermission()
                            shizukuTick++
                        }
                        HeadUnitAutoStart.Status.SHIZUKU_NOT_RUNNING,
                        HeadUnitAutoStart.Status.SHIZUKU_TOO_OLD -> {
                            context.packageManager.getLaunchIntentForPackage("moe.shizuku.privileged.api")?.let {
                                context.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                            } ?: onOpenSettings()
                        }
                        HeadUnitAutoStart.Status.READY,
                        HeadUnitAutoStart.Status.NO_ANDROID_AUTO -> onOpenSettings()
                    }
                },
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
            )
        }
        AnimatedVisibility(visible = !ignoringBattery) {
            BatteryGuardCard(
                onClick = { openBatteryOptimizationSettings(context) },
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
            )
        }
        Column(
            Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Spacer(Modifier.height(14.dp))
            val car = painterResource(R.drawable.ic_car)
            val warning = rememberVectorPainter(Icons.Rounded.Warning)
            val pocketHostActive = deviceRole == AppSettings.DeviceRole.POCKET_PHONE && relayState.hostRunning && state == HomeState.READY
            when {
                pocketHostActive && relayState.clientConnected -> StatusRing(RingMode.FULL, car, stringResource(R.string.ring_connected))
                pocketHostActive -> StatusRing(RingMode.SPIN, car, stringResource(R.string.ring_searching))
                state == HomeState.READY -> StatusRing(RingMode.IDLE, car, stringResource(R.string.ring_ready))
                state == HomeState.SEARCHING -> StatusRing(RingMode.SPIN, car, stringResource(R.string.ring_searching))
                state == HomeState.CONNECTING -> StatusRing(RingMode.SPIN, car, stringResource(R.string.ring_connecting))
                state == HomeState.CONNECTED -> StatusRing(RingMode.FULL, car, stringResource(R.string.ring_connected))
                state == HomeState.NEEDS_TAP -> StatusRing(RingMode.ALERT, painterResource(R.drawable.ic_touch_app), stringResource(R.string.ring_needs_tap))
                state == HomeState.NOT_FOUND -> StatusRing(RingMode.ALERT, warning, stringResource(R.string.ring_not_found))
                state == HomeState.WIFI_OFF -> StatusRing(RingMode.ALERT, warning, stringResource(R.string.ring_wifi_off))
            }
            Spacer(Modifier.height(18.dp))
            val pin = AppSettings.relayPin(context)
            val title = when {
                pocketHostActive && relayState.clientConnected -> stringResource(R.string.home_pocket_connected_title)
                pocketHostActive -> stringResource(R.string.home_pocket_waiting_title, pin)
                state == HomeState.READY && deviceRole == AppSettings.DeviceRole.POCKET_PHONE -> stringResource(R.string.role_pocket_title)
                state == HomeState.READY && deviceRole == AppSettings.DeviceRole.CAR_DONGLE -> stringResource(R.string.role_dongle_title)
                state == HomeState.READY -> stringResource(R.string.home_ready_title)
                state == HomeState.NEEDS_TAP -> stringResource(R.string.home_needs_tap_title)
                state == HomeState.CONNECTED -> carName
                state == HomeState.SEARCHING -> if (isQdWifi) stringResource(R.string.home_qd_wifi_searching_title) else (searchName ?: stringResource(R.string.nearby_your_car))
                state == HomeState.CONNECTING -> searchName ?: stringResource(R.string.home_connecting_title)
                state == HomeState.NOT_FOUND -> if (connection.wireless == WirelessPhase.FAILED) {
                    stringResource(R.string.home_failed_title, searchName ?: "")
                } else {
                    stringResource(R.string.home_not_found_title)
                }
                state == HomeState.WIFI_OFF -> stringResource(R.string.home_wifi_off_title)
                else -> stringResource(R.string.home_ready_title)
            }
            val body = when {
                pocketHostActive && relayState.clientConnected -> stringResource(R.string.relay_status_connected, relayState.connectedPeer ?: "")
                pocketHostActive -> stringResource(R.string.home_pocket_waiting_body)
                state == HomeState.READY && deviceRole == AppSettings.DeviceRole.POCKET_PHONE -> stringResource(R.string.home_pocket_idle_body, pin)
                state == HomeState.READY && deviceRole == AppSettings.DeviceRole.CAR_DONGLE -> stringResource(R.string.home_dongle_idle_body, pin)
                state == HomeState.READY -> stringResource(R.string.home_ready_body)
                state == HomeState.NEEDS_TAP -> stringResource(R.string.home_needs_tap_body)
                state == HomeState.CONNECTED -> stringResource(R.string.home_connected_body)
                state == HomeState.SEARCHING -> stringResource(if (isQdWifi) R.string.home_qd_wifi_searching_body else R.string.home_searching_body)
                state == HomeState.CONNECTING -> stringResource(R.string.home_connecting_body)
                state == HomeState.NOT_FOUND -> stringResource(R.string.home_not_found_body)
                state == HomeState.WIFI_OFF -> stringResource(R.string.home_wifi_off_body)
                else -> stringResource(R.string.home_ready_body)
            }
            AnimatedContent(
                targetState = title to body,
                transitionSpec = { fadeIn() togetherWith fadeOut() },
                label = "homeText",
            ) { (t, b) ->
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    if (state == HomeState.CONNECTED) {
                        CarNameHeader(name = t, onRename = { showRenameCarDialog(context, connection) })
                    } else {
                        Text(t, style = MaterialTheme.typography.headlineMedium, color = Dash.Text, textAlign = TextAlign.Center)
                    }
                    Spacer(Modifier.height(6.dp))
                    Text(b, style = MaterialTheme.typography.bodyLarge, color = Dash.Muted, textAlign = TextAlign.Center)
                }
            }
            AnimatedVisibility(visible = showStats && liveStats.isNotBlank()) {
                val linkTag = if (connection.link == CarLink.CABLE) {
                    stringResource(R.string.link_cable_short)
                } else {
                    connection.wirelessProtocol ?: stringResource(R.string.link_wireless_short)
                }
                LiveStatsPill(linkTag = linkTag, stats = liveStats, modifier = Modifier.padding(top = 10.dp))
            }
            if (state == HomeState.NEEDS_TAP) {
                Spacer(Modifier.height(16.dp))
                MenuHint(stringResource(R.string.menu_start_server))
            }
            if (state == HomeState.NOT_FOUND) {
                connection.suggestion?.let { found -> Spacer(Modifier.height(14.dp)); SuggestionTile(found.name) { startWireless(context, found.address, found.name) } }
            }
            Spacer(Modifier.height(18.dp))
        }
        Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(36.dp, Alignment.CenterHorizontally)) {
                Telltale(painterResource(R.drawable.ic_server), stringResource(R.string.tile_server), if (serverRunning) Lamp.ON else Lamp.ALERT)
                val cable = carConnected && connection.link == CarLink.CABLE
                Telltale(
                    painterResource(if (cable) R.drawable.ic_usb else R.drawable.ic_wifi),
                    stringResource(
                        when {
                            !carConnected -> R.string.tile_link
                            cable -> R.string.link_cable_short
                            else -> R.string.link_wireless_short
                        },
                    ),
                    when {
                        carConnected -> Lamp.ON
                        state == HomeState.WIFI_OFF -> Lamp.ALERT
                        else -> Lamp.OFF
                    },
                )
                Telltale(painterResource(R.drawable.ic_car), stringResource(R.string.tile_car), if (carConnected) Lamp.ON else Lamp.OFF)
            }
            Spacer(Modifier.height(14.dp))
            HomeActions(state, connection, deviceRole, relayState, onOpenNearby, onOpenRelay)
        }
        DashBottomBar(
            onOpenWireless = onOpenRelay,
            onOpenSettings = onOpenSettings,
            onShareLogs = {
                scope.launch {
                    runCatching { withContext(Dispatchers.IO) { DiagnosticLogger(context, "app").shareAllLogsIntent() } }
                        .onSuccess { context.startActivity(Intent.createChooser(it, null)) }
                        .onFailure { Toast.makeText(context, it.toString(), Toast.LENGTH_LONG).show() }
                }
            },
        )
    }
}

private fun showRenameCarDialog(context: Context, connection: ConnectionSnapshot) {
    val carId = connection.carId ?: connection.target?.address ?: "default_car"
    val currentName = connection.carName.orEmpty()
    val input = EditText(context).apply {
        setText(currentName)
        hint = context.getString(R.string.home_rename_car_hint)
    }
    AlertDialog.Builder(context)
        .setTitle(R.string.home_rename_car_title)
        .setView(input)
        .setPositiveButton(R.string.save) { _, _ ->
            val v = input.text.toString().trim()
            CarProfiles.setCarAlias(context, carId, v)
            ConnectionStateHolder.update { it.copy(carName = v.ifEmpty { it.carModel ?: it.carName }) }
        }
        .setNegativeButton(R.string.cancel, null)
        .show()
}

@Composable
private fun CarNameHeader(name: String, onRename: () -> Unit) {
    Row(
        Modifier
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClick = onRename)
            .padding(horizontal = 10.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.Center,
    ) {
        Text(name, style = MaterialTheme.typography.headlineMedium, color = Dash.Text, textAlign = TextAlign.Center)
        Spacer(Modifier.width(8.dp))
        Icon(rememberVectorPainter(Icons.Rounded.Edit), contentDescription = stringResource(R.string.home_tap_to_rename), tint = Dash.Teal, modifier = Modifier.size(18.dp))
    }
}

@Composable
private fun LiveStatsPill(linkTag: String, stats: String, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(12.dp)
    Row(
        modifier
            .clip(shape)
            .background(Dash.Tile)
            .border(1.dp, Dash.Teal.copy(alpha = 0.35f), shape)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(linkTag, color = Dash.Teal, fontSize = 11.sp, fontWeight = FontWeight.ExtraBold)
        Spacer(Modifier.width(8.dp))
        Text(stats, color = Dash.Muted, fontSize = 11.sp)
    }
}

@Composable
private fun BatteryGuardCard(onClick: () -> Unit, modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(14.dp)
    Row(
        modifier
            .fillMaxWidth()
            .clip(shape)
            .background(Dash.Tile)
            .border(1.dp, Dash.Amber.copy(alpha = 0.55f), shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(rememberVectorPainter(Icons.Rounded.Warning), contentDescription = null, tint = Dash.Amber, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.home_battery_title), color = Dash.Text, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Bold)
            Text(stringResource(R.string.home_battery_body), color = Dash.Muted, style = MaterialTheme.typography.bodySmall)
        }
        Spacer(Modifier.width(8.dp))
        Text(stringResource(R.string.home_battery_fix), color = Dash.Amber, style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.ExtraBold)
    }
}

/** The main and secondary actions; each state offers its own next step. */
@Composable
private fun HomeActions(
    state: HomeState,
    connection: ConnectionSnapshot,
    deviceRole: AppSettings.DeviceRole,
    relayState: dev.caraalink.relay.RelayUiState,
    onOpenNearby: () -> Unit,
    onOpenRelay: () -> Unit,
) {
    val context = LocalContext.current
    val isQdWifi = connection.wirelessProtocol?.startsWith("QDLink") == true
    when (state) {
        HomeState.READY -> when (deviceRole) {
            AppSettings.DeviceRole.POCKET_PHONE -> {
                if (relayState.hostRunning) {
                    AmberButton(stringResource(R.string.relay_stop_host), { stopPocketRelayService(context) })
                    Spacer(Modifier.height(4.dp))
                    DashLink(stringResource(R.string.home_open_hotspot)) { openHotspotSettings(context) }
                } else {
                    GlowButton(stringResource(R.string.relay_start_host), { startPocketRelayService(context) })
                    Spacer(Modifier.height(4.dp))
                    DashLink(stringResource(R.string.home_open_relay_setup), onOpenRelay)
                }
            }
            AppSettings.DeviceRole.CAR_DONGLE -> {
                GlowButton(stringResource(R.string.home_open_relay_setup), onOpenRelay)
            }
            AppSettings.DeviceRole.NORMAL -> {
                GlowButton(stringResource(R.string.home_open_relay_setup), onOpenRelay)
            }
        }
        HomeState.SEARCHING, HomeState.CONNECTING -> {
            if (isQdWifi) {
                GlowButton(stringResource(R.string.home_open_hotspot), { openHotspotSettings(context) })
                Spacer(Modifier.height(4.dp))
                DashLink(stringResource(R.string.home_stop_wireless)) { stopLink(context) }
            } else {
                DashLink(stringResource(R.string.home_use_another_car), onOpenNearby)
            }
        }
        HomeState.CONNECTED -> if (connection.link == CarLink.WIRELESS) DashLink(stringResource(R.string.home_disconnect)) { stopLink(context) }
        HomeState.NEEDS_TAP -> AmberButton(stringResource(R.string.open_aa), { AndroidAutoServer.openSettings(context) })
        HomeState.NOT_FOUND -> {
            GlowButton(stringResource(R.string.home_try_again), { retryWireless(context, connection) })
            Spacer(Modifier.height(4.dp))
            DashLink(stringResource(R.string.home_choose_car), onOpenNearby)
        }
        HomeState.WIFI_OFF -> {
            AmberButton(stringResource(R.string.home_wifi_settings), { context.startActivity(Intent(Settings.Panel.ACTION_WIFI)) })
            Spacer(Modifier.height(4.dp))
            DashLink(stringResource(R.string.home_try_again)) { retryWireless(context, connection) }
        }
    }
}

/** Zips the logs and opens the share sheet, so a tester far away can send them over any chat app. */
@Composable
fun SendLogsLink() {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    Spacer(Modifier.height(4.dp))
    DashLink(stringResource(R.string.home_send_logs)) {
        scope.launch {
            runCatching { withContext(Dispatchers.IO) { DiagnosticLogger(context, "app").shareAllLogsIntent() } }
                .onSuccess { context.startActivity(Intent.createChooser(it, null)) }
                .onFailure { Toast.makeText(context, it.toString(), Toast.LENGTH_LONG).show() }
        }
    }
}

/** A device with the remembered car's name, one tap away. */
@Composable
private fun SuggestionTile(name: String, onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(Dash.Tile)
            .border(1.dp, Dash.Teal.copy(alpha = 0.6f), RoundedCornerShape(16.dp))
            .clickable(onClick = onClick)
            .padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_car), contentDescription = null, tint = Dash.Teal)
        Spacer(Modifier.width(12.dp))
        Text(stringResource(R.string.home_found_nearby, name), color = Dash.Text, style = MaterialTheme.typography.bodyLarge)
    }
}

@Composable
private fun ShizukuStatusCard(
    status: HeadUnitAutoStart.Status,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val isAlert = status == HeadUnitAutoStart.Status.NEEDS_PERMISSION ||
        status == HeadUnitAutoStart.Status.SHIZUKU_NOT_RUNNING ||
        status == HeadUnitAutoStart.Status.SHIZUKU_TOO_OLD
    val isReady = status == HeadUnitAutoStart.Status.READY
    val accent = when {
        isAlert -> Dash.Amber
        isReady -> Dash.Teal
        else -> Dash.Muted
    }
    val textRes = when (status) {
        HeadUnitAutoStart.Status.OFF -> R.string.home_shizuku_off
        HeadUnitAutoStart.Status.NEEDS_PERMISSION -> R.string.home_shizuku_grant
        HeadUnitAutoStart.Status.SHIZUKU_NOT_RUNNING -> R.string.home_shizuku_not_running
        HeadUnitAutoStart.Status.SHIZUKU_TOO_OLD -> R.string.settings_shizuku_too_old
        HeadUnitAutoStart.Status.NO_ANDROID_AUTO -> R.string.settings_shizuku_no_aa
        HeadUnitAutoStart.Status.READY -> R.string.home_shizuku_ready
    }
    Row(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Dash.Tile)
            .border(1.dp, accent.copy(alpha = if (isAlert || isReady) 0.55f else 0.25f), RoundedCornerShape(14.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_server), contentDescription = null, tint = accent, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(10.dp))
        Text(stringResource(textRes), color = if (isAlert || isReady) Dash.Text else Dash.Muted, style = MaterialTheme.typography.bodyMedium)
    }
}
