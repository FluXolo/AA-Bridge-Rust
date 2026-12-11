package dev.caraalink.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight

/** Rust-red dashboard palette: dark ember surface, Rust-red when active, amber for alerts. */
object Dash {
    val Background = Color(0xFF0E0A0A)
    val Tile = Color(0xFF1A1212)
    val TileBorder = Color(0xFF332020)
    val Track = Color(0xFF281717)
    val Teal = Color(0xFFE85D3F)
    val Cyan = Color(0xFFFF7A59)
    val Amber = Color(0xFFFBBF24)
    val Orange = Color(0xFFF59E0B)
    val Text = Color(0xFFF7F1F0)
    val Muted = Color(0xFFB29D9A)
    val GlowTeal = Color(0xFF36120E)
    val GlowAmber = Color(0xFF2A1D0A)
    val GlowIdle = Color(0xFF1F1010)
}

private val Scheme = darkColorScheme(
    primary = Dash.Teal, onPrimary = Color(0xFF260802),
    primaryContainer = Dash.GlowTeal, onPrimaryContainer = Color(0xFFFFDAD2),
    secondary = Dash.Cyan, onSecondary = Color(0xFF2A0902),
    tertiary = Dash.Amber, onTertiary = Color(0xFF1A0F02),
    tertiaryContainer = Dash.GlowAmber, onTertiaryContainer = Color(0xFFFDE68A),
    error = Dash.Amber, onError = Color(0xFF1A0F02),
    background = Dash.Background, onBackground = Dash.Text,
    surface = Dash.Background, onSurface = Dash.Text,
    surfaceVariant = Dash.Track, onSurfaceVariant = Dash.Muted,
    surfaceContainerLowest = Color(0xFF100B0B), surfaceContainerLow = Color(0xFF161010),
    surfaceContainer = Dash.Tile, surfaceContainerHigh = Color(0xFF201515), surfaceContainerHighest = Color(0xFF261818),
    outline = Dash.TileBorder, outlineVariant = Dash.Track,
)

private val Base = Typography()
private val Type = Base.copy(
    headlineMedium = Base.headlineMedium.copy(fontWeight = FontWeight.ExtraBold),
    headlineSmall = Base.headlineSmall.copy(fontWeight = FontWeight.ExtraBold),
    titleLarge = Base.titleLarge.copy(fontWeight = FontWeight.Bold),
    titleMedium = Base.titleMedium.copy(fontWeight = FontWeight.Bold),
    labelLarge = Base.labelLarge.copy(fontWeight = FontWeight.Bold),
)

@Composable
fun AaBridgeTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = Scheme, typography = Type, content = content)
}
