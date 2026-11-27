package dev.caraalink.ui

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.foundation.LocalIndication
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.caraalink.R
import dev.caraalink.ui.theme.Dash

enum class RingMode { IDLE, SPIN, FULL, ALERT }

/** The surface, with a soft wash of the status colour at the top. */
fun Modifier.dashGlow(glow: Color): Modifier = background(Dash.Background).drawBehind {
    drawRect(Brush.radialGradient(listOf(glow.copy(alpha = 0.55f), Dash.Background), center = Offset(size.width / 2, size.height * 0.25f), radius = size.width))
}

/** Bouncy springs, as Material's expressive motion uses for shape and size. */
private fun <T> bouncy() = spring<T>(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMediumLow)

/**
 * A pressable shape that morphs while held: its corners go from [rest] to [pressed] and it dips a
 * little, springing back on release.
 */
@Composable
fun MorphBox(
    onClick: () -> Unit,
    fill: Color,
    modifier: Modifier = Modifier,
    rest: Dp = 32.dp,
    pressed: Dp = 14.dp,
    content: @Composable () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val down by source.collectIsPressedAsState()
    val corner by animateDpAsState(if (down) pressed else rest, bouncy(), label = "corner")
    val scale by animateFloatAsState(if (down) 0.95f else 1f, bouncy(), label = "scale")
    val shape = RoundedCornerShape(corner)
    Box(
        modifier
            .graphicsLayer { scaleX = scale; scaleY = scale }
            .clip(shape)
            .background(fill)
            .clickable(interactionSource = source, indication = LocalIndication.current, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { content() }
}

/** The status ring: a thick round-capped arc that turns while searching and closes when connected. */
@Composable
fun StatusRing(mode: RingMode, icon: Painter, label: String, modifier: Modifier = Modifier) {
    val motion = rememberInfiniteTransition(label = "ring")
    val angle by motion.animateFloat(0f, 360f, infiniteRepeatable(tween(1200, easing = LinearEasing)), label = "spin")
    val sweep by motion.animateFloat(40f, 160f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "sweep")
    val alert = mode == RingMode.ALERT
    val line = if (alert) Dash.Amber else Dash.Teal
    // The centre tile pops in with a spring whenever the state changes.
    val pop by animateFloatAsState(if (mode == RingMode.IDLE) 0.92f else 1f, bouncy(), label = "pop")
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(196.dp), contentAlignment = Alignment.Center) {
            Canvas(Modifier.fillMaxSize()) {
                val width = 14.dp.toPx()
                val inset = width / 2
                val arcSize = androidx.compose.ui.geometry.Size(size.width - inset * 2, size.height - inset * 2)
                val topLeft = Offset(inset, inset)
                drawArc(Dash.Track, 0f, 360f, false, topLeft, arcSize, style = Stroke(width))
                when (mode) {
                    RingMode.IDLE -> Unit
                    RingMode.SPIN -> rotate(angle) {
                        drawArc(line, 0f, sweep, false, topLeft, arcSize, style = Stroke(width, cap = StrokeCap.Round))
                    }
                    RingMode.FULL, RingMode.ALERT ->
                        drawArc(line, -90f, 360f, false, topLeft, arcSize, style = Stroke(width, cap = StrokeCap.Round))
                }
            }
            Box(
                Modifier
                    .size(124.dp)
                    .graphicsLayer { scaleX = pop; scaleY = pop }
                    .clip(RoundedCornerShape(40.dp))
                    .background(if (alert) Dash.GlowAmber else Dash.GlowTeal),
                contentAlignment = Alignment.Center,
            ) {
                Icon(icon, contentDescription = null, tint = if (alert) Dash.Amber else Dash.OnGlowTeal, modifier = Modifier.size(52.dp))
            }
        }
        Spacer(Modifier.height(16.dp))
        Box(
            Modifier.clip(CircleShape).background(if (alert) Dash.GlowAmber else Dash.Secondary).padding(horizontal = 16.dp, vertical = 6.dp),
        ) {
            Text(label, color = if (alert) Dash.Amber else Dash.OnSecondary, fontSize = 14.sp, fontWeight = FontWeight.Bold)
        }
    }
}

enum class Lamp { ON, OFF, ALERT }

/** One status light as a tonal tile: filled when fine, orange when it needs the driver, quiet when off. */
@Composable
fun Telltale(icon: Painter, label: String, lamp: Lamp) {
    val (bg, fg) = when (lamp) {
        Lamp.ON -> Dash.GlowTeal to Dash.OnGlowTeal
        Lamp.ALERT -> Dash.GlowAmber to Dash.Amber
        Lamp.OFF -> Dash.Tile to Dash.Muted.copy(alpha = 0.5f)
    }
    val corner by animateDpAsState(if (lamp == Lamp.ON) 28.dp else 18.dp, bouncy(), label = "lamp")
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(60.dp).clip(RoundedCornerShape(corner)).background(bg), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = fg, modifier = Modifier.size(26.dp))
        }
        Spacer(Modifier.height(6.dp))
        Text(label, color = if (lamp == Lamp.OFF) Dash.Muted.copy(alpha = 0.6f) else Dash.Muted, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
    }
}

/** The main action: a tall filled pill in the accent colour. */
@Composable
fun GlowButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    MorphBox(onClick, Dash.Teal, modifier.fillMaxWidth().height(64.dp)) {
        Text(text, color = Dash.OnAccent, fontSize = 18.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
    }
}

/** The main action when something needs the driver: the same pill in orange. */
@Composable
fun AmberButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    MorphBox(onClick, Dash.Amber, modifier.fillMaxWidth().height(64.dp)) {
        Text(text, color = Dash.OnAmber, fontSize = 18.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
    }
}

/** The secondary action: a tonal pill. */
@Composable
fun DashLink(text: String, onClick: () -> Unit) {
    MorphBox(onClick, Dash.Secondary, Modifier.padding(vertical = 4.dp).height(48.dp), rest = 24.dp, pressed = 12.dp) {
        Text(text, color = Dash.OnSecondary, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(horizontal = 22.dp))
    }
}

/** The author's name, under the title and at the foot of Settings. */
@Composable
fun Byline(modifier: Modifier = Modifier) {
    // The build in every screenshot a user sends.
    Text(
        "${stringResource(R.string.made_by)} · v${dev.caraalink.BuildConfig.VERSION_NAME} (${dev.caraalink.BuildConfig.GIT_SHA})",
        modifier, color = Dash.Muted.copy(alpha = 0.7f), fontSize = 11.sp,
    )
}

/** The app name, large and heavy, with the settings gear on a tonal tile. */
@Composable
fun DashTopBar(onOpenSettings: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = 24.dp, end = 16.dp, top = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column {
            Text(stringResource(R.string.app_name), color = Dash.Text, fontSize = 32.sp, fontWeight = FontWeight.ExtraBold)
            Byline()
        }
        MorphBox(onOpenSettings, Dash.GlowTeal, Modifier.size(52.dp), rest = 26.dp, pressed = 14.dp) {
            Icon(Icons.Rounded.Settings, contentDescription = stringResource(R.string.settings), tint = Dash.OnGlowTeal, modifier = Modifier.size(24.dp))
        }
    }
}
