package com.biglexj.synapse.ui.screens

import android.Manifest
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.Cameraswitch
import androidx.compose.material.icons.rounded.Cast
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.MicOff
import androidx.compose.material.icons.rounded.Monitor
import androidx.compose.material.icons.rounded.PictureInPictureAlt
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material.icons.rounded.VideocamOff
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import com.biglexj.synapse.BuildConfig
import com.biglexj.synapse.R
import com.biglexj.synapse.core.DiscoveredPc
import com.biglexj.synapse.core.MonitorTransport
import com.biglexj.synapse.core.WebcamResolution
import com.biglexj.synapse.monitor.TouchContact
import com.biglexj.synapse.ui.SynapseUiState

@Composable
fun HomeScreen(
    state: SynapseUiState,
    onOpenConnectionsSettings: () -> Unit,
    onDisconnectSession: () -> Unit,
    onReconnectSession: () -> Unit,
    onSelectDiscoveredPc: (DiscoveredPc) -> Unit,
    onConnectMonitor: () -> Unit,
    onDisconnectMonitor: () -> Unit,
    onAttachSurface: (Surface?) -> Unit,
    onDetachSurface: (Surface) -> Unit,
    onSetExpanded: (Boolean) -> Unit,
    onSetKeyboardOpen: (Boolean) -> Unit,
    onSetTouchClick: (Boolean) -> Unit,
    onEnterPip: () -> Unit,
    onToggleMirrorOnPc: () -> Unit,
    onToggleMic: () -> Unit,
    onToggleSpeaker: () -> Unit,
    onToggleWebcam: () -> Unit,
    onSwitchWebcamFacing: () -> Unit,
    onSetWebcamResolution: (WebcamResolution) -> Unit,
    onAttachWebcamPreviewSurface: (Surface?) -> Unit,
    onSetClipboardSyncEnabled: (Boolean) -> Unit,
    onSendText: (String) -> Unit,
    onSendKey: (Int, Int) -> Unit,
    onSendTap: (Float, Float, Boolean) -> Unit,
    onSendTouch: (List<TouchContact>) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val micPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) onToggleMic()
    }
    val requestMicToggle = {
        if (state.micActive) {
            onToggleMic()
        } else {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.RECORD_AUDIO,
            ) == PackageManager.PERMISSION_GRANTED
            if (granted) {
                onToggleMic()
            } else {
                micPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
            }
        }
    }

    val cameraPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        if (granted) onToggleWebcam()
    }
    val requestWebcamToggle = {
        if (state.webcamActive) {
            onToggleWebcam()
        } else {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.CAMERA,
            ) == PackageManager.PERMISSION_GRANTED
            if (granted) {
                onToggleWebcam()
            } else {
                cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
            }
        }
    }

    val aspect = remember(state.monitorVideoWidth, state.monitorVideoHeight) {
        val w = state.monitorVideoWidth.coerceAtLeast(1).toFloat()
        val h = state.monitorVideoHeight.coerceAtLeast(1).toFloat()
        (w / h).coerceIn(0.5f, 3.5f)
    }

    val hasAnyPc = state.isPaired || state.discoveredPcs.isNotEmpty() || state.settings.pcAddress.isNotBlank()
    val activePcName = state.settings.pcName.ifBlank {
        state.discoveredPcs.firstOrNull()?.deviceName.orEmpty().ifBlank { "PC Synapse" }
    }
    val transportLabel = if (state.settings.monitorTransport == MonitorTransport.USB) "USB" else "Wi-Fi"

    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .imePadding(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // Cabecera limpia
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Image(
                        painter = painterResource(id = R.drawable.synapse_logo),
                        contentDescription = "Synapse",
                        modifier = Modifier
                            .size(34.dp)
                            .clip(RoundedCornerShape(9.dp)),
                    )
                    Spacer(Modifier.width(10.dp))
                    Text(
                        text = "Synapse",
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.Bold,
                    )
                    Spacer(Modifier.width(8.dp))
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = MaterialTheme.colorScheme.surfaceVariant,
                    ) {
                        Text(
                            text = "v${BuildConfig.VERSION_NAME}",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                        )
                    }
                }
            }
        }

        // Sección 1: Equipo activo con silueta y fondo de pantalla real del PC (estilo Smart Connect, cero ruido)
        item {
            if (hasAnyPc) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(22.dp))
                        .clickable(onClick = onOpenConnectionsSettings)
                        .padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    PcLaptopPreview(wallpaper = state.pcWallpaper)

                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(
                            text = activePcName,
                            style = MaterialTheme.typography.headlineSmall,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            Surface(
                                shape = CircleShape,
                                color = if (state.sessionDisconnected) {
                                    MaterialTheme.colorScheme.surfaceVariant
                                } else {
                                    MaterialTheme.colorScheme.primary.copy(alpha = 0.2f)
                                },
                                modifier = Modifier.size(26.dp),
                            ) {
                                Box(contentAlignment = Alignment.Center) {
                                    Icon(
                                        imageVector = if (state.settings.monitorTransport == MonitorTransport.USB) {
                                            Icons.Rounded.Usb
                                        } else {
                                            Icons.Rounded.Wifi
                                        },
                                        contentDescription = null,
                                        tint = if (state.sessionDisconnected) {
                                            MaterialTheme.colorScheme.onSurfaceVariant
                                        } else {
                                            MaterialTheme.colorScheme.primary
                                        },
                                        modifier = Modifier.size(15.dp),
                                    )
                                }
                            }
                            if (state.sessionDisconnected) {
                                Surface(
                                    onClick = onReconnectSession,
                                    shape = RoundedCornerShape(999.dp),
                                    color = MaterialTheme.colorScheme.primaryContainer,
                                ) {
                                    Row(
                                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.Link,
                                            contentDescription = null,
                                            tint = MaterialTheme.colorScheme.onPrimaryContainer,
                                            modifier = Modifier.size(14.dp),
                                        )
                                        Text(
                                            text = "Conectar",
                                            style = MaterialTheme.typography.labelMedium,
                                            fontWeight = FontWeight.SemiBold,
                                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                                        )
                                    }
                                }
                            } else {
                                Surface(
                                    onClick = onDisconnectSession,
                                    shape = RoundedCornerShape(999.dp),
                                    color = Color.Transparent,
                                ) {
                                    Row(
                                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.Close,
                                            contentDescription = null,
                                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.size(15.dp),
                                        )
                                        Text(
                                            text = "Desconectar",
                                            style = MaterialTheme.typography.labelLarge,
                                            fontWeight = FontWeight.Medium,
                                            color = MaterialTheme.colorScheme.onSurface,
                                        )
                                    }
                                }
                            }
                        }
                    }

                    if (state.discoveredPcs.size > 1) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
                        ) {
                            state.discoveredPcs.forEach { pc ->
                                FilterChip(
                                    selected = state.settings.pcAddress == pc.baseUrl,
                                    onClick = { onSelectDiscoveredPc(pc) },
                                    label = { Text(pc.deviceName) },
                                )
                            }
                        }
                    }
                }
            } else {
                Card(
                    shape = RoundedCornerShape(22.dp),
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                    ),
                    border = BorderStroke(
                        1.dp,
                        MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f),
                    ),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(20.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.surfaceVariant,
                            modifier = Modifier.size(56.dp),
                        ) {
                            Box(contentAlignment = Alignment.Center) {
                                Icon(
                                    Icons.Rounded.Computer,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.size(28.dp),
                                )
                            }
                        }
                        Text(
                            text = "Sin equipo detectado",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = "Abre Synapse en tu PC Windows o Linux en la misma red local.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            textAlign = TextAlign.Center,
                        )
                        Button(onClick = onOpenConnectionsSettings) {
                            Text("Configurar en Ajustes")
                        }
                    }
                }
            }
        }

        // Sección 2: Cuadrícula 2×2 limpia de acciones rápidas
        item {
            Column(
                modifier = Modifier.alpha(if (state.sessionDisconnected) 0.55f else 1f),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    HomeActionTile(
                        icon = Icons.Rounded.Monitor,
                        title = "Monitor del PC",
                        subtitle = if (state.monitorActive) "Activo · Expandir" else "Ver pantalla",
                        active = state.monitorActive,
                        onClick = {
                            if (state.monitorActive) {
                                onSetExpanded(true)
                            } else {
                                onConnectMonitor()
                            }
                        },
                    )
                    HomeActionTile(
                        icon = Icons.Rounded.Cast,
                        title = "Clonar en PC",
                        subtitle = when {
                            state.mirrorBusy -> "Conectando…"
                            state.mirrorOnPcActive -> "Activo · Detener"
                            else -> "Proyectar móvil"
                        },
                        active = state.mirrorOnPcActive,
                        onClick = onToggleMirrorOnPc,
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    val micSub = if (state.micActive) {
                        "▮".repeat((state.micLevel * 6).toInt().coerceIn(0, 6)).padEnd(6, '▯')
                    } else {
                        "Usar como micro"
                    }
                    HomeActionTile(
                        icon = if (state.micActive) Icons.Rounded.Mic else Icons.Rounded.MicOff,
                        title = "Micrófono",
                        subtitle = micSub,
                        active = state.micActive,
                        onClick = requestMicToggle,
                    )
                    HomeActionTile(
                        icon = if (state.speakerActive) {
                            Icons.AutoMirrored.Rounded.VolumeUp
                        } else {
                            Icons.AutoMirrored.Rounded.VolumeOff
                        },
                        title = "Parlante",
                        subtitle = if (state.speakerActive) "Audio en vivo" else "Escuchar el PC",
                        active = state.speakerActive,
                        onClick = onToggleSpeaker,
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    val camSub = when {
                        state.webcamActive && state.webcamFps > 0 ->
                            "${state.settings.webcamResolution.label} · ${state.webcamFps} fps"
                        state.webcamActive -> "Transmitiendo…"
                        else -> "Usar como webcam"
                    }
                    HomeActionTile(
                        icon = if (state.webcamActive) Icons.Rounded.Videocam else Icons.Rounded.VideocamOff,
                        title = "Cámara web",
                        subtitle = camSub,
                        active = state.webcamActive,
                        onClick = requestWebcamToggle,
                    )
                    val clipSub = when {
                        !state.settings.clipboardSyncEnabled -> "Desactivado"
                        state.clipboardSyncConnected -> "Sincronizado"
                        else -> "En espera"
                    }
                    HomeActionTile(
                        icon = Icons.Rounded.ContentPaste,
                        title = "Portapapeles",
                        subtitle = clipSub,
                        active = state.settings.clipboardSyncEnabled && state.clipboardSyncConnected,
                        onClick = { onSetClipboardSyncEnabled(!state.settings.clipboardSyncEnabled) },
                    )
                }
            }
        }

        // Vista previa activa de la cámara web del teléfono
        if (state.webcamActive) {
            item {
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                    ),
                    border = BorderStroke(
                        1.dp,
                        MaterialTheme.colorScheme.primary.copy(alpha = 0.45f),
                    ),
                ) {
                    Column(
                        modifier = Modifier.padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(
                                text = state.webcamStatusText ?: "Cámara web en vivo",
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            if (state.webcamFps > 0) {
                                Surface(
                                    shape = RoundedCornerShape(999.dp),
                                    color = MaterialTheme.colorScheme.primaryContainer,
                                ) {
                                    Text(
                                        text = "${state.webcamFps} fps",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onPrimaryContainer,
                                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
                                    )
                                }
                            }
                        }

                        val isScreenPortrait = LocalConfiguration.current.orientation == Configuration.ORIENTATION_PORTRAIT
                        val sensorLong = maxOf(state.webcamWidth, state.webcamHeight).coerceAtLeast(16).toFloat()
                        val sensorShort = minOf(state.webcamWidth, state.webcamHeight).coerceAtLeast(9).toFloat()
                        val sensorLandscapeRatio = (sensorLong / sensorShort).coerceIn(1.2f, 2.2f)

                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .aspectRatio(16f / 9f)
                                .clip(RoundedCornerShape(12.dp))
                                .background(Color.Black),
                            contentAlignment = Alignment.Center,
                        ) {
                            val surfaceModifier = if (isScreenPortrait) {
                                // En vertical: vista previa centrada con franjas negras laterales (sin estirar la imagen).
                                Modifier
                                    .fillMaxHeight()
                                    .aspectRatio(1f / sensorLandscapeRatio)
                            } else {
                                // Al girar el teléfono a horizontal: ocupa todo el encuadre panorámico.
                                Modifier
                                    .fillMaxWidth()
                                    .aspectRatio(sensorLandscapeRatio)
                            }
                            AndroidView(
                                factory = { ctx ->
                                    SurfaceView(ctx).apply {
                                        holder.addCallback(
                                            object : SurfaceHolder.Callback {
                                                override fun surfaceCreated(holder: SurfaceHolder) {
                                                    onAttachWebcamPreviewSurface(holder.surface)
                                                }

                                                override fun surfaceChanged(
                                                    holder: SurfaceHolder,
                                                    format: Int,
                                                    width: Int,
                                                    height: Int,
                                                ) {
                                                    onAttachWebcamPreviewSurface(holder.surface)
                                                }

                                                override fun surfaceDestroyed(holder: SurfaceHolder) {
                                                    onAttachWebcamPreviewSurface(null)
                                                }
                                            },
                                        )
                                    }
                                },
                                modifier = surfaceModifier,
                            )
                        }

                        Row(
                            modifier = Modifier.horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            AssistChip(
                                onClick = onSwitchWebcamFacing,
                                label = {
                                    Text(if (state.settings.webcamFrontFacing) "Frontal" else "Trasera")
                                },
                                leadingIcon = {
                                    Icon(
                                        Icons.Rounded.Cameraswitch,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                            WebcamResolution.entries.forEach { res ->
                                FilterChip(
                                    selected = state.settings.webcamResolution == res,
                                    onClick = { onSetWebcamResolution(res) },
                                    label = { Text(res.label) },
                                )
                            }
                            OutlinedButton(onClick = onToggleWebcam) {
                                Text("Detener")
                            }
                        }
                    }
                }
            }
        }

        // Vista previa activa del monitor (solo visible cuando el monitor está conectado)
        if (state.monitorActive) {
            item {
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.surfaceContainerLowest,
                    ),
                    border = BorderStroke(
                        1.dp,
                        MaterialTheme.colorScheme.primary.copy(alpha = 0.45f),
                    ),
                ) {
                    Column(
                        modifier = Modifier.padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Text(
                                text = "Monitor en vivo",
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.Bold,
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                AssistChip(
                                    onClick = { onSetExpanded(true) },
                                    label = { Text("Expandir") },
                                    leadingIcon = {
                                        Icon(
                                            Icons.Rounded.Fullscreen,
                                            contentDescription = null,
                                            modifier = Modifier.size(16.dp),
                                        )
                                    },
                                )
                                AssistChip(
                                    onClick = onEnterPip,
                                    label = { Text("PiP") },
                                    leadingIcon = {
                                        Icon(
                                            Icons.Rounded.PictureInPictureAlt,
                                            contentDescription = null,
                                            modifier = Modifier.size(16.dp),
                                        )
                                    },
                                )
                            }
                        }

                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .aspectRatio(aspect)
                                .clip(RoundedCornerShape(12.dp))
                                .background(Color.Black),
                            contentAlignment = Alignment.Center,
                        ) {
                            MonitorVideoSurface(
                                aspect = aspect,
                                videoWidth = state.monitorVideoWidth,
                                videoHeight = state.monitorVideoHeight,
                                touchClickEnabled = state.monitorTouchClickEnabled,
                                onAttachSurface = onAttachSurface,
                                onDetachSurface = onDetachSurface,
                                onTapCanvas = onSendTap,
                                onSendTouch = onSendTouch,
                                onToggleControls = { onSetExpanded(true) },
                            )
                        }

                        Row(
                            modifier = Modifier.horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            FilterChip(
                                selected = state.monitorTouchClickEnabled,
                                onClick = { onSetTouchClick(!state.monitorTouchClickEnabled) },
                                label = { Text("Clic táctil") },
                                leadingIcon = {
                                    Icon(
                                        Icons.Rounded.TouchApp,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                            FilterChip(
                                selected = state.monitorKeyboardOpen,
                                onClick = { onSetKeyboardOpen(!state.monitorKeyboardOpen) },
                                label = { Text("Teclado") },
                                leadingIcon = {
                                    Icon(
                                        Icons.Rounded.Keyboard,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                            OutlinedButton(onClick = onDisconnectMonitor) {
                                Text("Desconectar")
                            }
                        }

                        if (state.monitorKeyboardOpen) {
                            RemoteKeyboardPanel(
                                onSendText = onSendText,
                                onSendKey = onSendKey,
                                onClose = { onSetKeyboardOpen(false) },
                            )
                        }
                    }
                }
            }
        }

        // Avisos / errores solo cuando aplica (con acceso directo a Conexiones si falta autorización)
        val bannerMessage = state.monitorErrorText
            ?: state.webcamErrorText
            ?: state.feedback
            ?: state.audioStatusText
            ?: state.clipboardLastActivity
        val isErrorBanner = state.monitorErrorText != null ||
            state.webcamErrorText != null ||
            (state.feedback != null && state.feedbackIsError)
        val needsAuthAction = !state.isPaired && bannerMessage != null &&
            (bannerMessage.contains("autorizar", ignoreCase = true) ||
                bannerMessage.contains("QR", ignoreCase = true) ||
                bannerMessage.contains("Conexiones", ignoreCase = true))
        if (!bannerMessage.isNullOrBlank()) {
            item {
                Surface(
                    shape = RoundedCornerShape(14.dp),
                    color = if (isErrorBanner) {
                        MaterialTheme.colorScheme.error.copy(alpha = 0.14f)
                    } else {
                        MaterialTheme.colorScheme.secondaryContainer
                    },
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = bannerMessage,
                            style = MaterialTheme.typography.bodySmall,
                            color = if (isErrorBanner) {
                                MaterialTheme.colorScheme.error
                            } else {
                                MaterialTheme.colorScheme.onSecondaryContainer
                            },
                            modifier = Modifier.weight(1f),
                        )
                        if (needsAuthAction) {
                            TextButton(onClick = onOpenConnectionsSettings) {
                                Text("Autorizar")
                            }
                        }
                    }
                }
            }
        }

        item { Spacer(Modifier.height(8.dp)) }
    }
}

@Composable
private fun PcLaptopPreview(
    wallpaper: ImageBitmap?,
) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        // Bisel superior de pantalla con el fondo de pantalla real del PC
        Box(
            modifier = Modifier
                .width(176.dp)
                .height(104.dp)
                .clip(RoundedCornerShape(topStart = 12.dp, topEnd = 12.dp, bottomStart = 4.dp, bottomEnd = 4.dp))
                .background(Color(0xFF171A21))
                .padding(4.dp),
            contentAlignment = Alignment.Center,
        ) {
            if (wallpaper != null) {
                Image(
                    bitmap = wallpaper,
                    contentDescription = "Fondo de pantalla del PC",
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .fillMaxSize()
                        .clip(RoundedCornerShape(8.dp)),
                )
            } else {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .clip(RoundedCornerShape(8.dp))
                        .background(
                            Brush.linearGradient(
                                colors = listOf(
                                    MaterialTheme.colorScheme.primary.copy(alpha = 0.28f),
                                    MaterialTheme.colorScheme.surfaceVariant,
                                ),
                            ),
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Computer,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(34.dp),
                    )
                }
            }
        }
        // Base estilizada del equipo
        Box(
            modifier = Modifier
                .width(204.dp)
                .height(10.dp)
                .clip(RoundedCornerShape(bottomStart = 8.dp, bottomEnd = 8.dp))
                .background(
                    Brush.verticalGradient(
                        colors = listOf(Color(0xFF565E72), Color(0xFF2B303D)),
                    ),
                ),
            contentAlignment = Alignment.TopCenter,
        ) {
            Box(
                modifier = Modifier
                    .width(34.dp)
                    .height(3.dp)
                    .clip(RoundedCornerShape(bottomStart = 3.dp, bottomEnd = 3.dp))
                    .background(Color(0xFF1E222B)),
            )
        }
    }
}

@Composable
private fun RowScope.HomeActionTile(
    icon: ImageVector,
    title: String,
    subtitle: String,
    active: Boolean,
    onClick: () -> Unit,
) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(20.dp),
        color = if (active) {
            MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.78f)
        } else {
            MaterialTheme.colorScheme.surfaceContainerLowest
        },
        border = BorderStroke(
            width = if (active) 1.5.dp else 1.dp,
            color = if (active) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f)
            },
        ),
        modifier = Modifier
            .weight(1f)
            .heightIn(min = 120.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 18.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterVertically),
        ) {
            Icon(
                imageVector = icon,
                contentDescription = title,
                tint = if (active) {
                    MaterialTheme.colorScheme.onPrimaryContainer
                } else {
                    MaterialTheme.colorScheme.onSurface
                },
                modifier = Modifier.size(26.dp),
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                color = if (active) {
                    MaterialTheme.colorScheme.onPrimaryContainer
                } else {
                    MaterialTheme.colorScheme.onSurface
                },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
            Text(
                text = subtitle,
                style = MaterialTheme.typography.labelSmall,
                color = if (active) {
                    MaterialTheme.colorScheme.onPrimaryContainer.copy(alpha = 0.85f)
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                textAlign = TextAlign.Center,
            )
        }
    }
}
