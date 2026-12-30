package com.biglexj.synapse.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import com.biglexj.synapse.core.ThemeFamily
import com.biglexj.synapse.core.ThemeMode

val AuroraAccent = Color(0xFF00C999)

private val AuroraDarkColors = darkColorScheme(
    primary = AuroraAccent,
    onPrimary = Color(0xFF001F16),
    primaryContainer = Color(0xFF232326),
    onPrimaryContainer = AuroraAccent,
    secondary = AuroraAccent,
    onSecondary = Color(0xFF001F16),
    secondaryContainer = Color(0xFF1A332C),
    onSecondaryContainer = AuroraAccent,
    background = Color(0xFF141416),
    onBackground = Color(0xFFFFFFFF),
    surface = Color(0xFF1C1C1F),
    onSurface = Color(0xFFFFFFFF),
    surfaceVariant = Color(0xFF252529),
    onSurfaceVariant = Color(0xFFA1A1AA),
    outline = Color(0xFF2F2F35),
    error = Color(0xFFF43F5E),
    onError = Color(0xFFFFFFFF),
)

private val AuroraLightColors = lightColorScheme(
    primary = Color(0xFF009973),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFE6F8F3),
    onPrimaryContainer = Color(0xFF005C44),
    secondary = AuroraAccent,
    onSecondary = Color(0xFF001F16),
    secondaryContainer = Color(0xFFD9F7EE),
    onSecondaryContainer = Color(0xFF005C44),
    background = Color(0xFFF6F6F7),
    onBackground = Color(0xFF18181B),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF18181B),
    surfaceVariant = Color(0xFFEFEFF1),
    onSurfaceVariant = Color(0xFF5E5E66),
    outline = Color(0xFFD8D8DE),
    error = Color(0xFFE11D48),
    onError = Color(0xFFFFFFFF),
)

@Composable
fun SynapseTheme(
    family: ThemeFamily,
    mode: ThemeMode,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val dark = when (mode) {
        ThemeMode.SYSTEM -> isSystemInDarkTheme()
        ThemeMode.DARK -> true
        ThemeMode.LIGHT -> false
    }
    val colors = when (family) {
        ThemeFamily.DYNAMIC -> {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
            } else {
                if (dark) AuroraDarkColors else AuroraLightColors
            }
        }
        ThemeFamily.AURORA -> if (dark) AuroraDarkColors else AuroraLightColors
    }
    MaterialTheme(
        colorScheme = colors,
        content = content,
    )
}
