package dev.caraalink.ui.theme

import android.os.Build
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.shape.RoundedCornerShape

/**
 * Material 3 Expressive in spirit: the wallpaper's colours (Material You) on Android 12+, tonal
 * containers instead of outlines, big round shapes and heavy type. The names are the old dashboard
 * ones so every screen keeps compiling; [AaBridgeTheme] fills them from the colour scheme.
 */
object Dash {
    var Background = Color(0xFF141218)
    var Tile = Color(0xFF2B2930)
    var TileBorder = Color(0xFF2B2930)
    var Track = Color(0xFF36343B)
    /** The accent: the scheme's primary. */
    var Teal = Color(0xFFD0BCFF)
    var Cyan = Color(0xFFEFB8C8)
    var Amber = Color(0xFFFFB86B)
    var Orange = Color(0xFFFFB86B)
    var Text = Color(0xFFE6E0E9)
    var Muted = Color(0xFFCAC4D0)
    /** Tonal container for icon tiles. */
    var GlowTeal = Color(0xFF4F378B)
    var GlowAmber = Color(0xFF4A2800)
    var GlowIdle = Color(0xFF1D1B20)
    var OnAccent = Color(0xFF381E72)
    var OnGlowTeal = Color(0xFFEADDFF)
    var Secondary = Color(0xFF4A4458)
    var OnSecondary = Color(0xFFE8DEF8)
    val OnAmber = Color(0xFF2B1700)

    internal fun use(s: ColorScheme) {
        Background = s.surface
        Tile = s.surfaceContainerHigh
        TileBorder = s.surfaceContainerHigh
        Track = s.surfaceContainerHighest
        Teal = s.primary
        Cyan = s.tertiary
        Text = s.onSurface
        Muted = s.onSurfaceVariant
        GlowTeal = s.primaryContainer
        OnGlowTeal = s.onPrimaryContainer
        GlowIdle = s.surfaceContainerLow
        OnAccent = s.onPrimary
        Secondary = s.secondaryContainer
        OnSecondary = s.onSecondaryContainer
    }
}

/** Used below Android 12, where there are no wallpaper colours: Material's baseline purple. */
private val Fallback = darkColorScheme(
    primary = Color(0xFFD0BCFF), onPrimary = Color(0xFF381E72),
    primaryContainer = Color(0xFF4F378B), onPrimaryContainer = Color(0xFFEADDFF),
    secondary = Color(0xFFCCC2DC), onSecondary = Color(0xFF332D41),
    secondaryContainer = Color(0xFF4A4458), onSecondaryContainer = Color(0xFFE8DEF8),
    tertiary = Color(0xFFEFB8C8), onTertiary = Color(0xFF492532),
    background = Color(0xFF141218), onBackground = Color(0xFFE6E0E9),
    surface = Color(0xFF141218), onSurface = Color(0xFFE6E0E9),
    surfaceVariant = Color(0xFF49454F), onSurfaceVariant = Color(0xFFCAC4D0),
    surfaceContainerLowest = Color(0xFF0F0D13), surfaceContainerLow = Color(0xFF1D1B20),
    surfaceContainer = Color(0xFF211F26), surfaceContainerHigh = Color(0xFF2B2930), surfaceContainerHighest = Color(0xFF36343B),
    outline = Color(0xFF938F99), outlineVariant = Color(0xFF49454F),
)

private val Base = Typography()
private val Type = Base.copy(
    displaySmall = Base.displaySmall.copy(fontWeight = FontWeight.ExtraBold),
    headlineLarge = Base.headlineLarge.copy(fontWeight = FontWeight.ExtraBold),
    headlineMedium = Base.headlineMedium.copy(fontWeight = FontWeight.ExtraBold),
    headlineSmall = Base.headlineSmall.copy(fontWeight = FontWeight.Bold),
    titleLarge = Base.titleLarge.copy(fontWeight = FontWeight.Bold),
    titleMedium = Base.titleMedium.copy(fontWeight = FontWeight.Bold),
    bodyLarge = Base.bodyLarge.copy(fontSize = 17.sp, lineHeight = 25.sp),
    labelLarge = Base.labelLarge.copy(fontWeight = FontWeight.Bold),
)

private val Shape = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(20.dp),
    large = RoundedCornerShape(28.dp),
    extraLarge = RoundedCornerShape(36.dp),
)

@Composable
fun AaBridgeTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val scheme = remember {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) dynamicDarkColorScheme(context) else Fallback
    }
    Dash.use(scheme)
    MaterialTheme(colorScheme = scheme, typography = Type, shapes = Shape, content = content)
}
