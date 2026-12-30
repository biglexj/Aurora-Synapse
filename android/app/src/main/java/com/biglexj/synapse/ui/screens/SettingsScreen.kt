package com.biglexj.synapse.ui.screens

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Contrast
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Monitor
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material.icons.rounded.WbSunny
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.biglexj.synapse.BuildConfig
import com.biglexj.synapse.R
import com.biglexj.synapse.core.AppLauncher
import com.biglexj.synapse.core.MonitorTransport
import com.biglexj.synapse.core.ThemeFamily
import com.biglexj.synapse.core.ThemeMode
import com.biglexj.synapse.core.WebcamResolution
import com.biglexj.synapse.ui.SynapseUiState

enum class MobileSettingsTab(val label: String, val icon: ImageVector) {
    GENERAL("General", Icons.Rounded.Tune),
    CONNECTIONS("Conexiones", Icons.Rounded.Link),
    MONITOR("Monitor", Icons.Rounded.Monitor),
}

@Composable
fun SettingsScreen(
    state: SynapseUiState,
    selectedTab: MobileSettingsTab,
    onSelectTab: (MobileSettingsTab) -> Unit,
    onScanQr: () -> Unit,
    onPairWithCode: (String, String) -> Unit,
    onScanLan: () -> Unit,
    onCheckPc: (String) -> Unit,
    onRevokePairing: () -> Unit,
    onSelectTransport: (MonitorTransport) -> Unit,
    onThemeFamilyChange: (ThemeFamily) -> Unit,
    onThemeModeChange: (ThemeMode) -> Unit,
    onAutoKeyboardOnTextTapChange: (Boolean) -> Unit,
    onTouchClickChange: (Boolean) -> Unit,
    onClipboardSyncChange: (Boolean) -> Unit,
    onWebcamResolutionChange: (WebcamResolution) -> Unit,
    onWebcamFrontFacingChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current

    Column(modifier = modifier.fillMaxSize()) {
        // Cabecera + 3 pestañas limpias (General, Conexiones, Monitor)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 10.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = "Ajustes",
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Personaliza Synapse, tus equipos y el monitor",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MobileSettingsTab.entries.forEach { tab ->
                    FilterChip(
                        selected = selectedTab == tab,
                        onClick = { onSelectTab(tab) },
                        label = { Text(tab.label, maxLines = 1, softWrap = false) },
                        leadingIcon = {
                            Icon(
                                imageVector = tab.icon,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                    )
                }
            }
        }

        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            when (selectedTab) {
                MobileSettingsTab.GENERAL -> {
                    item {
                        SettingsSectionHeader(
                            title = "Apariencia",
                            icon = Icons.Rounded.Palette,
                        ) {
                            Card(
                                shape = RoundedCornerShape(20.dp),
                                colors = CardDefaults.cardColors(
                                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                ),
                                border = BorderStroke(
                                    1.dp,
                                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                                ),
                            ) {
                                Column(
                                    modifier = Modifier.padding(16.dp),
                                    verticalArrangement = Arrangement.spacedBy(16.dp),
                                ) {
                                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                            Text(
                                                text = "Tema de la aplicación",
                                                style = MaterialTheme.typography.titleMedium,
                                                fontWeight = FontWeight.SemiBold,
                                            )
                                            Text(
                                                text = "Elige entre colores dinámicos del sistema o la paleta Aurora",
                                                style = MaterialTheme.typography.bodySmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        }
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                                        ) {
                                            // Dinámico siempre a la izquierda por mayor peso visual
                                            listOf(ThemeFamily.DYNAMIC, ThemeFamily.AURORA).forEach { family ->
                                                val icon = when (family) {
                                                    ThemeFamily.DYNAMIC -> Icons.Rounded.Palette
                                                    ThemeFamily.AURORA -> Icons.Rounded.AutoAwesome
                                                }
                                                ExpressiveOptionTile(
                                                    icon = icon,
                                                    title = family.label,
                                                    selected = state.settings.themeFamily == family,
                                                    compactLabel = false,
                                                    minHeight = 54.dp,
                                                    iconSize = 20.dp,
                                                    cornerRadius = 16.dp,
                                                    onClick = { onThemeFamilyChange(family) },
                                                )
                                            }
                                        }
                                    }

                                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                            Text(
                                                text = "Modo de color",
                                                style = MaterialTheme.typography.titleMedium,
                                                fontWeight = FontWeight.SemiBold,
                                            )
                                            Text(
                                                text = "Alterna entre apariencia clara, oscura o del sistema",
                                                style = MaterialTheme.typography.bodySmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        }
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                                        ) {
                                            ThemeMode.entries.forEach { mode ->
                                                val icon = when (mode) {
                                                    ThemeMode.SYSTEM -> Icons.Rounded.Contrast
                                                    ThemeMode.LIGHT -> Icons.Rounded.WbSunny
                                                    ThemeMode.DARK -> Icons.Rounded.DarkMode
                                                }
                                                ExpressiveOptionTile(
                                                    icon = icon,
                                                    title = mode.label,
                                                    selected = state.settings.themeMode == mode,
                                                    compactLabel = true,
                                                    minHeight = 50.dp,
                                                    iconSize = 18.dp,
                                                    cornerRadius = 16.dp,
                                                    onClick = { onThemeModeChange(mode) },
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    item {
                        SettingsSectionHeader(
                            title = "Portapapeles universal",
                            icon = Icons.Rounded.ContentPaste,
                        ) {
                            Card(
                                shape = RoundedCornerShape(20.dp),
                                colors = CardDefaults.cardColors(
                                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                ),
                                border = BorderStroke(
                                    1.dp,
                                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                                ),
                            ) {
                                Column {
                                    SettingsSwitchRow(
                                        title = "Sincronización automática (PC ↔ teléfono)",
                                        subtitle = "Comparte texto e imágenes copiadas (hasta 8 MB) al estar conectado",
                                        checked = state.settings.clipboardSyncEnabled,
                                        onCheckedChange = onClipboardSyncChange,
                                    )
                                    val clipStatus = when {
                                        !state.settings.clipboardSyncEnabled -> "Desactivado"
                                        state.clipboardSyncConnected -> "Canal sincronizado en red local"
                                        else -> "Esperando conexión con el PC"
                                    }
                                    Text(
                                        text = state.clipboardLastActivity?.let { "$clipStatus · $it" } ?: clipStatus,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 14.dp),
                                    )
                                }
                            }
                        }
                    }

                    item {
                        SettingsSectionHeader(
                            title = "Acerca de",
                            icon = Icons.Rounded.Info,
                        ) {
                            Card(
                                shape = RoundedCornerShape(20.dp),
                                colors = CardDefaults.cardColors(
                                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                ),
                                border = BorderStroke(
                                    1.dp,
                                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                                ),
                            ) {
                                Column(
                                    modifier = Modifier.padding(16.dp),
                                    verticalArrangement = Arrangement.spacedBy(12.dp),
                                ) {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                                    ) {
                                        Image(
                                            painter = painterResource(id = R.drawable.synapse_logo),
                                            contentDescription = "Synapse",
                                            modifier = Modifier
                                                .size(44.dp)
                                                .clip(RoundedCornerShape(12.dp)),
                                        )
                                        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                            Row(
                                                verticalAlignment = Alignment.CenterVertically,
                                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                            ) {
                                                Text(
                                                    text = "Synapse",
                                                    style = MaterialTheme.typography.titleMedium,
                                                    fontWeight = FontWeight.Bold,
                                                )
                                                Surface(
                                                    shape = RoundedCornerShape(6.dp),
                                                    color = MaterialTheme.colorScheme.primaryContainer,
                                                ) {
                                                    Text(
                                                        text = "v${BuildConfig.VERSION_NAME}",
                                                        style = MaterialTheme.typography.labelSmall,
                                                        fontWeight = FontWeight.Bold,
                                                        color = MaterialTheme.colorScheme.onPrimaryContainer,
                                                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                                                    )
                                                }
                                            }
                                            Text(
                                                text = "Orquestador y puente multiplataforma del ecosistema biglexj.",
                                                style = MaterialTheme.typography.bodySmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        }
                                    }

                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        AboutFactChip(title = "Autor", value = "biglexj © 2026")
                                        AboutFactChip(title = "Licencia", value = "GNU GPL v2.0")
                                    }
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        AboutFactChip(title = "Plataforma", value = "Android · Compose")
                                        AboutFactChip(title = "Puertos", value = "LAN 49295 · Vid 49297")
                                    }

                                    Text(
                                        text = "Conecta tu móvil con tus equipos Windows y Linux en red local para usar pantalla, audio, clonado y aplicaciones del ecosistema sin servicios externos.",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )

                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .horizontalScroll(rememberScrollState()),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        OutlinedButton(
                                            onClick = { AppLauncher.openExternalUrl(context, "https://www.biglexj.com/donaciones") },
                                        ) {
                                            Text("Donaciones")
                                        }
                                        OutlinedButton(
                                            onClick = { AppLauncher.openExternalUrl(context, "https://buymeacoffee.com/biglexj") },
                                        ) {
                                            Text("Buy Me a Coffee")
                                        }
                                        OutlinedButton(
                                            onClick = { AppLauncher.openExternalUrl(context, "https://github.com/biglexj") },
                                        ) {
                                            Text("GitHub")
                                        }
                                        OutlinedButton(
                                            onClick = { AppLauncher.openExternalUrl(context, "https://www.biglexj.com/") },
                                        ) {
                                            Text("Biglex J web")
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                MobileSettingsTab.CONNECTIONS -> {
                    item {
                        ConnectionsSettingsContent(
                            state = state,
                            onScanQr = onScanQr,
                            onPairWithCode = onPairWithCode,
                            onScanLan = onScanLan,
                            onCheckPc = onCheckPc,
                            onRevokePairing = onRevokePairing,
                            onSelectTransport = onSelectTransport,
                        )
                    }
                }

                MobileSettingsTab.MONITOR -> {
                    item {
                        SettingsSectionHeader(
                            title = "Resumen del monitor",
                            icon = Icons.Rounded.Monitor,
                        ) {
                            Card(
                                shape = RoundedCornerShape(20.dp),
                                colors = CardDefaults.cardColors(
                                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                ),
                                border = BorderStroke(
                                    1.dp,
                                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                                ),
                            ) {
                                Column(
                                    modifier = Modifier.padding(16.dp),
                                    verticalArrangement = Arrangement.spacedBy(10.dp),
                                ) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        AboutFactChip(
                                            title = "Estado",
                                            value = if (state.monitorActive) "En vivo" else "En espera",
                                        )
                                        AboutFactChip(
                                            title = "Transporte",
                                            value = state.settings.monitorTransport.label,
                                        )
                                    }
                                    Text(
                                        text = "En pantalla completa puedes minimizar la barra flotante a una pestaña lateral semitransparente para ver vídeos sin interrupciones.",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }

                    item {
                        SettingsSectionHeader(
                            title = "Control e interacción",
                            icon = Icons.Rounded.Tune,
                        ) {
                            Card(
                                shape = RoundedCornerShape(20.dp),
                                colors = CardDefaults.cardColors(
                                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                ),
                                border = BorderStroke(
                                    1.dp,
                                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                                ),
                            ) {
                                Column {
                                    SettingsSwitchRow(
                                        title = "Teclado automático en cuadros de texto",
                                        subtitle = "Abre el teclado al tocar directamente un campo de texto en Windows",
                                        checked = state.settings.autoKeyboardOnTextTap,
                                        onCheckedChange = onAutoKeyboardOnTextTapChange,
                                    )
                                    SettingsSwitchRow(
                                        title = "Clic táctil activo",
                                        subtitle = "Toca la pantalla para controlar el cursor del PC directamente",
                                        checked = state.monitorTouchClickEnabled,
                                        onCheckedChange = onTouchClickChange,
                                    )
                                }
                            }
                        }
                    }

                    item {
                        SettingsSectionHeader(
                            title = "Cámara web del teléfono",
                            icon = Icons.Rounded.Videocam,
                        ) {
                            Card(
                                shape = RoundedCornerShape(20.dp),
                                colors = CardDefaults.cardColors(
                                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                                ),
                                border = BorderStroke(
                                    1.dp,
                                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                                ),
                            ) {
                                Column(
                                    modifier = Modifier.padding(16.dp),
                                    verticalArrangement = Arrangement.spacedBy(12.dp),
                                ) {
                                    Text(
                                        text = "Transmite tu cámara a 30 fps hacia Synapse PC por el canal directo de vídeo.",
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                        Text(
                                            text = "Cámara predeterminada",
                                            style = MaterialTheme.typography.labelMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                            FilterChip(
                                                selected = !state.settings.webcamFrontFacing,
                                                onClick = { onWebcamFrontFacingChange(false) },
                                                label = { Text("Trasera") },
                                            )
                                            FilterChip(
                                                selected = state.settings.webcamFrontFacing,
                                                onClick = { onWebcamFrontFacingChange(true) },
                                                label = { Text("Frontal") },
                                            )
                                        }
                                    }
                                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                        Text(
                                            text = "Resolución de vídeo",
                                            style = MaterialTheme.typography.labelMedium,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                            WebcamResolution.entries.forEach { res ->
                                                FilterChip(
                                                    selected = state.settings.webcamResolution == res,
                                                    onClick = { onWebcamResolutionChange(res) },
                                                    label = { Text("${res.label} (${res.width}×${res.height})") },
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            item { Spacer(Modifier.height(12.dp)) }
        }
    }
}

@Composable
private fun RowScope.AboutFactChip(
    title: String,
    value: String,
) {
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
        modifier = Modifier.weight(1f),
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                text = value,
                style = MaterialTheme.typography.bodySmall,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun ConnectionsSettingsContent(
    state: SynapseUiState,
    onScanQr: () -> Unit,
    onPairWithCode: (String, String) -> Unit,
    onScanLan: () -> Unit,
    onCheckPc: (String) -> Unit,
    onRevokePairing: () -> Unit,
    onSelectTransport: (MonitorTransport) -> Unit,
) {
    var addressInput by remember { mutableStateOf(state.settings.pcAddress) }
    var codeInput by remember { mutableStateOf("") }

    LaunchedEffect(state.settings.pcAddress) {
        if (state.settings.pcAddress.isNotBlank() &&
            (addressInput.isBlank() || state.discoveredPcs.any { it.baseUrl == state.settings.pcAddress })
        ) {
            addressInput = state.settings.pcAddress
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(18.dp)) {
        // Bloque 1: Red local (Pantalla y Audio — funciona automáticamente en la misma red)
        SettingsSectionHeader(
            title = "Equipo en red local (Pantalla y Audio)",
            icon = Icons.Rounded.Wifi,
        ) {
            Card(
                shape = RoundedCornerShape(20.dp),
                colors = CardDefaults.cardColors(
                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                ),
                border = BorderStroke(
                    1.dp,
                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                ),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        text = state.pcStatusText,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                    )

                    OutlinedTextField(
                        value = addressInput,
                        onValueChange = { addressInput = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("Dirección IP del equipo (Windows / Linux)") },
                        placeholder = { Text("http://192.168.1.121:49295") },
                        singleLine = true,
                    )

                    if (state.discoveredPcs.isNotEmpty()) {
                        Text(
                            text = "Equipos detectados en red local:",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(
                            modifier = Modifier.horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            state.discoveredPcs.forEach { pc ->
                                FilterChip(
                                    selected = addressInput.trim() == pc.baseUrl,
                                    onClick = {
                                        addressInput = pc.baseUrl
                                        onCheckPc(pc.baseUrl)
                                    },
                                    label = { Text("${pc.deviceName} (${pc.address})") },
                                )
                            }
                        }
                    }

                    Row(
                        modifier = Modifier.horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        OutlinedButton(
                            enabled = !state.scanningLan && !state.busy,
                            onClick = onScanLan,
                        ) {
                            Icon(
                                Icons.Rounded.Refresh,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(if (state.scanningLan) "Buscando…" else "Buscar en red")
                        }
                        OutlinedButton(
                            enabled = !state.busy,
                            onClick = { onCheckPc(addressInput) },
                        ) {
                            Text("Probar conexión")
                        }
                    }

                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            text = "Transporte del monitor",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            FilterChip(
                                selected = state.settings.monitorTransport == MonitorTransport.WIFI,
                                onClick = { onSelectTransport(MonitorTransport.WIFI) },
                                label = { Text("Wi-Fi LAN") },
                                leadingIcon = {
                                    Icon(
                                        Icons.Rounded.Wifi,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                            FilterChip(
                                selected = state.settings.monitorTransport == MonitorTransport.USB,
                                onClick = { onSelectTransport(MonitorTransport.USB) },
                                label = { Text("USB (adb reverse)") },
                                leadingIcon = {
                                    Icon(
                                        Icons.Rounded.Usb,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                        }
                    }
                }
            }
        }

        // Bloque 2: Autorización persistente para envíos de apps/enlaces y «Clonar en PC»
        SettingsSectionHeader(
            title = "Envíos y control remoto (Protocolo Synapse)",
            icon = Icons.Rounded.Link,
        ) {
            Card(
                shape = RoundedCornerShape(20.dp),
                colors = CardDefaults.cardColors(
                    containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                ),
                border = BorderStroke(
                    1.dp,
                    MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                ),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = if (state.isPaired) "Equipo autorizado" else "Sin autorizar",
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.Bold,
                            color = if (state.isPaired) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                        )
                        if (state.isPaired) {
                            OutlinedButton(
                                enabled = !state.busy,
                                onClick = onRevokePairing,
                            ) {
                                Text("Revocar")
                            }
                        }
                    }

                    Text(
                        text = "Solo necesario para abrir apps, enviar enlaces y lanzar «Clonar en PC» desde el móvil. El monitor y el audio funcionan sin esto.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )

                    if (!state.isPaired) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            OutlinedTextField(
                                value = codeInput,
                                onValueChange = { next ->
                                    codeInput = next.filter { it.isDigit() }.take(6)
                                },
                                modifier = Modifier.weight(1f),
                                label = { Text("Código de 6 dígitos") },
                                placeholder = { Text("Ej. 482915") },
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(
                                    keyboardType = KeyboardType.Number,
                                    imeAction = ImeAction.Done,
                                ),
                                keyboardActions = KeyboardActions(
                                    onDone = {
                                        if (codeInput.length == 6 && !state.busy) {
                                            onPairWithCode(codeInput, addressInput)
                                        }
                                    },
                                ),
                            )
                            Button(
                                onClick = { onPairWithCode(codeInput, addressInput) },
                                enabled = !state.busy && codeInput.length == 6,
                            ) {
                                Text("Autorizar")
                            }
                        }

                        OutlinedButton(
                            onClick = onScanQr,
                            enabled = !state.busy,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Icon(
                                Icons.Rounded.QrCodeScanner,
                                contentDescription = null,
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(Modifier.width(8.dp))
                            Text("Escanear QR")
                        }
                    }

                    if (!state.feedback.isNullOrBlank()) {
                        Surface(
                            shape = RoundedCornerShape(12.dp),
                            color = if (state.feedbackIsError) {
                                MaterialTheme.colorScheme.error.copy(alpha = 0.14f)
                            } else {
                                MaterialTheme.colorScheme.secondaryContainer
                            },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = state.feedback,
                                style = MaterialTheme.typography.bodySmall,
                                color = if (state.feedbackIsError) {
                                    MaterialTheme.colorScheme.error
                                } else {
                                    MaterialTheme.colorScheme.onSecondaryContainer
                                },
                                modifier = Modifier.padding(10.dp),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsSwitchRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable { onCheckedChange(!checked) }
            .padding(horizontal = 16.dp, vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Switch(
            checked = checked,
            onCheckedChange = onCheckedChange,
        )
    }
}

@Composable
private fun SettingsSectionHeader(
    title: String,
    icon: ImageVector,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(
            modifier = Modifier.padding(horizontal = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Bold,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        Column(
            modifier = Modifier.fillMaxWidth(),
            content = content,
        )
    }
}

@Composable
private fun RowScope.ExpressiveOptionTile(
    icon: ImageVector,
    title: String,
    selected: Boolean,
    compactLabel: Boolean,
    minHeight: Dp,
    iconSize: Dp,
    cornerRadius: Dp,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.96f else 1f,
        animationSpec = spring(dampingRatio = 0.65f, stiffness = 500f),
        label = "option_tile_press",
    )

    val containerColor = if (selected) {
        MaterialTheme.colorScheme.primaryContainer
    } else {
        Color.Transparent
    }
    val iconTint = if (selected) {
        MaterialTheme.colorScheme.onPrimaryContainer
    } else {
        MaterialTheme.colorScheme.primary
    }
    val titleColor = if (selected) {
        MaterialTheme.colorScheme.onPrimaryContainer
    } else {
        MaterialTheme.colorScheme.onSurface
    }
    val labelStyle = if (compactLabel) {
        MaterialTheme.typography.labelMedium
    } else {
        MaterialTheme.typography.labelLarge
    }

    Surface(
        modifier = Modifier
            .weight(1f)
            .heightIn(min = minHeight)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            },
        shape = RoundedCornerShape(cornerRadius),
        color = containerColor,
        border = BorderStroke(
            width = if (selected) 2.dp else 1.dp,
            color = if (selected) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.outlineVariant
            },
        ),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = minHeight)
                .clickable(
                    interactionSource = interactionSource,
                    indication = LocalIndication.current,
                    onClick = onClick,
                )
                .padding(horizontal = if (compactLabel) 6.dp else 12.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(
                if (compactLabel) 6.dp else 8.dp,
                Alignment.CenterHorizontally,
            ),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = title,
                tint = iconTint,
                modifier = Modifier.size(iconSize),
            )
            Text(
                text = title,
                style = labelStyle,
                fontWeight = if (selected) FontWeight.Bold else FontWeight.SemiBold,
                color = titleColor,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
