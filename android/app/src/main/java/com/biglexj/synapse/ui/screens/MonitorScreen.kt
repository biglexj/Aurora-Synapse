package com.biglexj.synapse.ui.screens

import android.Manifest
import android.content.pm.PackageManager
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.compose.ui.platform.LocalContext
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ChevronLeft
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DragIndicator
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.FullscreenExit
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.MicOff
import androidx.compose.material.icons.rounded.Monitor
import androidx.compose.material.icons.rounded.PictureInPictureAlt
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Remove
import androidx.compose.material.icons.rounded.ScreenRotation
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.Usb
import androidx.compose.material.icons.automirrored.rounded.VolumeOff
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.changedToDown
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.biglexj.synapse.core.MonitorTransport
import com.biglexj.synapse.monitor.StreamInputProtocol
import com.biglexj.synapse.monitor.TouchContact
import com.biglexj.synapse.ui.SynapseUiState
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

@Composable
fun MonitorScreen(
    state: SynapseUiState,
    isInPipMode: Boolean,
    onScanQr: () -> Unit,
    onScanLan: () -> Unit,
    onCheckPc: (String) -> Unit,
    onRevokePairing: () -> Unit,
    onSelectTransport: (MonitorTransport) -> Unit,
    onConnect: () -> Unit,
    onDisconnect: () -> Unit,
    onAttachSurface: (Surface?) -> Unit,
    onDetachSurface: (Surface) -> Unit = { onAttachSurface(null) },
    onSetExpanded: (Boolean) -> Unit,
    onSetKeyboardOpen: (Boolean) -> Unit,
    onSetTouchClick: (Boolean) -> Unit,
    onToggleOrientation: () -> Unit,
    onEnterPip: () -> Unit,
    onToggleMic: () -> Unit,
    onToggleSpeaker: () -> Unit,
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

    val aspect = remember(state.monitorVideoWidth, state.monitorVideoHeight) {
        val w = state.monitorVideoWidth.coerceAtLeast(1).toFloat()
        val h = state.monitorVideoHeight.coerceAtLeast(1).toFloat()
        (w / h).coerceIn(0.5f, 3.5f)
    }

    // 1. Modo Picture-in-Picture: solo el lienzo de vídeo nativo
    if (isInPipMode) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black),
            contentAlignment = Alignment.Center,
        ) {
            MonitorVideoSurface(
                aspect = aspect,
                videoWidth = state.monitorVideoWidth,
                videoHeight = state.monitorVideoHeight,
                touchClickEnabled = false,
                onAttachSurface = onAttachSurface,
                onDetachSurface = onDetachSurface,
                onTapCanvas = { _, _, _ -> },
                onSendTouch = {},
                onToggleControls = {},
            )
        }
        return
    }

    // 2. Modo Expandido (Pantalla completa inmersiva respetando la calidad nativa del teléfono)
    if (state.monitorExpanded) {
        ExpandedMonitorOverlay(
            state = state,
            aspect = aspect,
            onAttachSurface = onAttachSurface,
            onDetachSurface = onDetachSurface,
            onSetExpanded = onSetExpanded,
            onSetKeyboardOpen = onSetKeyboardOpen,
            onSetTouchClick = onSetTouchClick,
            onToggleOrientation = onToggleOrientation,
            onEnterPip = onEnterPip,
            onToggleMic = requestMicToggle,
            onToggleSpeaker = onToggleSpeaker,
            onSendText = onSendText,
            onSendKey = onSendKey,
            onSendTap = onSendTap,
            onSendTouch = onSendTouch,
            onDisconnect = onDisconnect,
        )
        return
    }

    // 3. Vista normal dentro de la pestaña Monitor
    LazyColumn(
        modifier = modifier
            .fillMaxSize()
            .imePadding(),
        contentPadding = PaddingValues(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Monitor,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                    )
                    Column {
                        Text(
                            text = "Monitor del PC",
                            style = MaterialTheme.typography.titleLarge,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = "Estado: ${state.monitorStatusText}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                if (state.monitorActive) {
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        IconButton(onClick = requestMicToggle) {
                            Icon(
                                if (state.micActive) Icons.Rounded.Mic else Icons.Rounded.MicOff,
                                contentDescription = "Micrófono",
                                tint = if (state.micActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        IconButton(onClick = onToggleSpeaker) {
                            Icon(
                                if (state.speakerActive) Icons.AutoMirrored.Rounded.VolumeUp else Icons.AutoMirrored.Rounded.VolumeOff,
                                contentDescription = "Parlante",
                                tint = if (state.speakerActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        IconButton(onClick = onEnterPip) {
                            Icon(
                                Icons.Rounded.PictureInPictureAlt,
                                contentDescription = "Modo PiP",
                                tint = MaterialTheme.colorScheme.primary,
                            )
                        }
                        IconButton(onClick = { onSetExpanded(true) }) {
                            Icon(
                                Icons.Rounded.Fullscreen,
                                contentDescription = "Expandir",
                                tint = MaterialTheme.colorScheme.primary,
                            )
                        }
                    }
                }
            }
        }

        item {
            Card(
                shape = RoundedCornerShape(16.dp),
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLowest),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f)),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = "Pantalla nativa",
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            AssistChip(
                                enabled = state.monitorActive,
                                onClick = { onSetKeyboardOpen(!state.monitorKeyboardOpen) },
                                label = { Text("Teclado", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(Icons.Rounded.Keyboard, contentDescription = null, modifier = Modifier.size(16.dp))
                                },
                            )
                            AssistChip(
                                enabled = state.monitorActive,
                                onClick = { onSetExpanded(true) },
                                label = { Text("Expandir", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(Icons.Rounded.Fullscreen, contentDescription = null, modifier = Modifier.size(16.dp))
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
                            touchClickEnabled = state.monitorActive && state.monitorTouchClickEnabled,
                            onAttachSurface = onAttachSurface,
                            onDetachSurface = onDetachSurface,
                            onTapCanvas = onSendTap,
                            onSendTouch = onSendTouch,
                            onToggleControls = {
                                if (state.monitorActive) onSetExpanded(true)
                            },
                        )
                        if (!state.monitorActive) {
                            Surface(
                                shape = RoundedCornerShape(12.dp),
                                color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.92f),
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Icon(
                                        Icons.Rounded.Monitor,
                                        contentDescription = null,
                                        tint = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.size(18.dp),
                                    )
                                    Spacer(Modifier.width(8.dp))
                                    Text(
                                        text = "Pulsa «Conectar monitor» abajo para iniciar",
                                        style = MaterialTheme.typography.bodySmall,
                                        fontWeight = FontWeight.Medium,
                                    )
                                }
                            }
                        }
                    }

                    if (state.monitorActive) {
                        Row(
                            modifier = Modifier.horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            FilterChip(
                                selected = state.monitorTouchClickEnabled,
                                onClick = { onSetTouchClick(!state.monitorTouchClickEnabled) },
                                label = { Text("Pantalla táctil", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(Icons.Rounded.TouchApp, contentDescription = null, modifier = Modifier.size(16.dp))
                                },
                            )
                            FilterChip(
                                selected = state.micActive,
                                onClick = requestMicToggle,
                                label = { Text(if (state.micActive) "Mic activo" else "Micrófono", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(
                                        if (state.micActive) Icons.Rounded.Mic else Icons.Rounded.MicOff,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                            FilterChip(
                                selected = state.speakerActive,
                                onClick = onToggleSpeaker,
                                label = { Text(if (state.speakerActive) "Parlante ON" else "Parlante", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(
                                        if (state.speakerActive) Icons.AutoMirrored.Rounded.VolumeUp else Icons.AutoMirrored.Rounded.VolumeOff,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                            AssistChip(
                                onClick = onEnterPip,
                                label = { Text("Modo PiP", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(Icons.Rounded.PictureInPictureAlt, contentDescription = null, modifier = Modifier.size(16.dp))
                                },
                            )
                            AssistChip(
                                onClick = onToggleOrientation,
                                label = { Text("Rotar", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(Icons.Rounded.ScreenRotation, contentDescription = null, modifier = Modifier.size(16.dp))
                                },
                            )
                        }
                    } else {
                        Row(
                            modifier = Modifier.horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            FilterChip(
                                selected = state.micActive,
                                onClick = requestMicToggle,
                                label = { Text(if (state.micActive) "Mic activo" else "Usar como micrófono", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(
                                        if (state.micActive) Icons.Rounded.Mic else Icons.Rounded.MicOff,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                            FilterChip(
                                selected = state.speakerActive,
                                onClick = onToggleSpeaker,
                                label = { Text(if (state.speakerActive) "Parlante ON" else "Usar como parlante", maxLines = 1, softWrap = false) },
                                leadingIcon = {
                                    Icon(
                                        if (state.speakerActive) Icons.AutoMirrored.Rounded.VolumeUp else Icons.AutoMirrored.Rounded.VolumeOff,
                                        contentDescription = null,
                                        modifier = Modifier.size(16.dp),
                                    )
                                },
                            )
                        }
                    }

                    if (state.audioStatusText != null) {
                        Text(
                            text = if (state.micActive) {
                                val bars = "▮".repeat((state.micLevel * 8).toInt().coerceIn(0, 8)).padEnd(8, '▯')
                                "${state.audioStatusText}  $bars"
                            } else {
                                state.audioStatusText
                            },
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }

                    if (state.monitorActive && state.monitorKeyboardOpen) {
                        RemoteKeyboardPanel(
                            onSendText = onSendText,
                            onSendKey = onSendKey,
                            onClose = { onSetKeyboardOpen(false) },
                        )
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (state.monitorActive) {
                            OutlinedButton(onClick = onDisconnect) {
                                Text("Desconectar")
                            }
                        } else {
                            Button(onClick = onConnect) {
                                Text("Conectar monitor")
                            }
                            if (state.settings.monitorTransport == MonitorTransport.WIFI) {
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
                                    Text(if (state.scanningLan) "Buscando…" else "Buscar PC")
                                }
                            }
                        }
                    }

                    if (state.monitorErrorText != null) {
                        Text(
                            text = state.monitorErrorText,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            }
        }

        item {
            MonitorConnectionCard(
                state = state,
                onScanQr = onScanQr,
                onScanLan = onScanLan,
                onCheckPc = onCheckPc,
                onRevokePairing = onRevokePairing,
                onSelectTransport = onSelectTransport,
            )
        }
    }
}

internal object FloatingDockMath {
    /** Devuelve true si el centro horizontal está en el 50% derecho (o más allá). */
    fun shouldDockRight(centerX: Float, containerWidth: Float): Boolean {
        if (containerWidth <= 0f) return true
        return centerX >= containerWidth * 0.5f
    }

    /** Posición X objetivo del asa minimizada pegada al costado izquierdo o derecho. */
    fun dockedHandleX(dockedRight: Boolean, containerWidth: Float, handleWidth: Float): Float {
        return if (dockedRight) {
            (containerWidth - handleWidth).coerceAtLeast(0f)
        } else {
            0f
        }
    }

    /** Posición X inicial de la barra expandida, centrada al entrar o anclada al costado activo. */
    fun expandedToolbarX(
        dockedRight: Boolean,
        centered: Boolean,
        containerWidth: Float,
        toolbarWidth: Float,
        marginPx: Float,
    ): Float {
        val maxX = (containerWidth - toolbarWidth - marginPx).coerceAtLeast(marginPx)
        if (centered) {
            return ((containerWidth - toolbarWidth) / 2f).coerceIn(marginPx, maxX)
        }
        return if (dockedRight) maxX else marginPx
    }

    /** Restringe una coordenada dentro de los límites visibles del contenedor. */
    fun clampAxis(value: Float, min: Float, max: Float): Float {
        if (max <= min) return min
        return value.coerceIn(min, max)
    }
}

@Composable
private fun ExpandedMonitorOverlay(
    state: SynapseUiState,
    aspect: Float,
    onAttachSurface: (Surface?) -> Unit,
    onDetachSurface: (Surface) -> Unit,
    onSetExpanded: (Boolean) -> Unit,
    onSetKeyboardOpen: (Boolean) -> Unit,
    onSetTouchClick: (Boolean) -> Unit,
    onToggleOrientation: () -> Unit,
    onEnterPip: () -> Unit,
    onToggleMic: () -> Unit,
    onToggleSpeaker: () -> Unit,
    onSendText: (String) -> Unit,
    onSendKey: (Int, Int) -> Unit,
    onSendTap: (Float, Float, Boolean) -> Unit,
    onSendTouch: (List<TouchContact>) -> Unit,
    onDisconnect: () -> Unit,
) {
    var minimized by rememberSaveable { mutableStateOf(false) }
    var dockedRight by rememberSaveable { mutableStateOf(true) }
    var hasBeenDocked by rememberSaveable { mutableStateOf(false) }
    var yFraction by rememberSaveable { mutableFloatStateOf(0.06f) }

    var toolbarDraggedHorizontally by remember { mutableStateOf(false) }
    var toolbarInitialized by remember { mutableStateOf(false) }
    var toolbarWidthPx by remember { mutableFloatStateOf(0f) }
    var toolbarHeightPx by remember { mutableFloatStateOf(0f) }
    var isDraggingToolbar by remember { mutableStateOf(false) }
    var isDraggingHandle by remember { mutableStateOf(false) }

    val toolbarXAnim = remember { Animatable(0f) }
    val toolbarYAnim = remember { Animatable(0f) }
    val handleXAnim = remember { Animatable(0f) }
    val handleYAnim = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current

    val handleWidthDp = 32.dp
    val handleHeightDp = 56.dp
    val handleWidthPx = with(density) { handleWidthDp.toPx() }
    val handleHeightPx = with(density) { handleHeightDp.toPx() }
    val sideMarginPx = with(density) { 10.dp.toPx() }
    val topSafePx = with(density) { 14.dp.toPx() }
    val bottomSafePx = with(density) { 14.dp.toPx() }
    val handleTopSafePx = with(density) { 28.dp.toPx() }
    val handleBottomSafePx = with(density) { 28.dp.toPx() }

    BackHandler {
        if (state.monitorKeyboardOpen) {
            onSetKeyboardOpen(false)
        } else {
            onSetExpanded(false)
        }
    }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black)
            .imePadding(),
    ) {
        val containerWidth = constraints.maxWidth.toFloat()
        val containerHeight = constraints.maxHeight.toFloat()
        val latestWidth by rememberUpdatedState(containerWidth)
        val latestHeight by rememberUpdatedState(containerHeight)
        val latestToolbarWidth by rememberUpdatedState(toolbarWidthPx)
        val latestToolbarHeight by rememberUpdatedState(toolbarHeightPx)

        // Reposicionar barra expandida al medir, rotar o restaurar desde el costado.
        LaunchedEffect(containerWidth, containerHeight, toolbarWidthPx, toolbarHeightPx, minimized) {
            if (!minimized && !isDraggingToolbar && toolbarWidthPx > 0f && containerWidth > 0f && containerHeight > 0f) {
                val maxX = (containerWidth - toolbarWidthPx - sideMarginPx).coerceAtLeast(sideMarginPx)
                val maxY = (containerHeight - toolbarHeightPx - bottomSafePx).coerceAtLeast(topSafePx)
                val targetX = if (toolbarInitialized && toolbarDraggedHorizontally) {
                    FloatingDockMath.clampAxis(toolbarXAnim.value, sideMarginPx, maxX)
                } else {
                    FloatingDockMath.expandedToolbarX(
                        dockedRight = dockedRight,
                        centered = !hasBeenDocked,
                        containerWidth = containerWidth,
                        toolbarWidth = toolbarWidthPx,
                        marginPx = sideMarginPx,
                    )
                }
                val targetY = FloatingDockMath.clampAxis(
                    topSafePx + yFraction * (maxY - topSafePx).coerceAtLeast(0f),
                    topSafePx,
                    maxY,
                )
                toolbarXAnim.snapTo(targetX)
                toolbarYAnim.snapTo(targetY)
                toolbarInitialized = true
            }
        }

        // Reajustar el asa minimizada si cambia la orientación o tamaño de pantalla.
        LaunchedEffect(containerWidth, containerHeight) {
            if (minimized && !isDraggingHandle && containerWidth > 0f && containerHeight > 0f) {
                val targetX = FloatingDockMath.dockedHandleX(dockedRight, containerWidth, handleWidthPx)
                val maxY = (containerHeight - handleHeightPx - handleBottomSafePx).coerceAtLeast(handleTopSafePx)
                val targetY = FloatingDockMath.clampAxis(
                    handleTopSafePx + yFraction * (maxY - handleTopSafePx).coerceAtLeast(0f),
                    handleTopSafePx,
                    maxY,
                )
                handleXAnim.snapTo(targetX)
                handleYAnim.snapTo(targetY)
            }
        }

        val minimizeToEdge: () -> Unit = {
            if (state.monitorKeyboardOpen) {
                onSetKeyboardOpen(false)
            }
            val resolvedDockRight = if (toolbarDraggedHorizontally || !hasBeenDocked) {
                val centerX = toolbarXAnim.value + toolbarWidthPx / 2f
                FloatingDockMath.shouldDockRight(centerX, containerWidth)
            } else {
                dockedRight
            }
            dockedRight = resolvedDockRight
            hasBeenDocked = true

            val handleMaxY = (containerHeight - handleHeightPx - handleBottomSafePx).coerceAtLeast(handleTopSafePx)
            val startHandleY = FloatingDockMath.clampAxis(
                toolbarYAnim.value + (toolbarHeightPx - handleHeightPx) / 2f,
                handleTopSafePx,
                handleMaxY,
            )
            val travelY = (handleMaxY - handleTopSafePx).coerceAtLeast(1f)
            yFraction = ((startHandleY - handleTopSafePx) / travelY).coerceIn(0f, 1f)

            val startHandleX = FloatingDockMath.clampAxis(
                toolbarXAnim.value + (toolbarWidthPx - handleWidthPx) / 2f,
                0f,
                (containerWidth - handleWidthPx).coerceAtLeast(0f),
            )
            val targetHandleX = FloatingDockMath.dockedHandleX(resolvedDockRight, containerWidth, handleWidthPx)

            scope.launch {
                handleYAnim.snapTo(startHandleY)
                handleXAnim.snapTo(startHandleX)
                minimized = true
                handleXAnim.animateTo(
                    targetValue = targetHandleX,
                    animationSpec = spring(
                        dampingRatio = Spring.DampingRatioNoBouncy,
                        stiffness = Spring.StiffnessMedium,
                    ),
                )
            }
        }

        val restoreFromEdge: () -> Unit = {
            toolbarDraggedHorizontally = false
            toolbarInitialized = false
            minimized = false
        }

        Box(
            modifier = Modifier.fillMaxSize(),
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
                onToggleControls = {
                    if (minimized) restoreFromEdge() else minimizeToEdge()
                },
            )
        }

        if (!minimized) {
            val rowScrollState = rememberScrollState()
            val showResolution = maxWidth >= 520.dp
            val btnMod = Modifier.size(36.dp)
            val iconMod = Modifier.size(20.dp)
            Surface(
                shape = RoundedCornerShape(999.dp),
                color = Color.Black.copy(alpha = if (isDraggingToolbar) 0.86f else 0.74f),
                contentColor = Color.White,
                border = BorderStroke(
                    1.dp,
                    Color.White.copy(alpha = if (isDraggingToolbar) 0.36f else 0.16f),
                ),
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .widthIn(max = (maxWidth - 16.dp).coerceAtLeast(120.dp))
                    .offset {
                        IntOffset(
                            toolbarXAnim.value.roundToInt(),
                            toolbarYAnim.value.roundToInt(),
                        )
                    }
                    .alpha(if (toolbarInitialized) 1f else 0f)
                    .onSizeChanged { size ->
                        toolbarWidthPx = size.width.toFloat()
                        toolbarHeightPx = size.height.toFloat()
                    }
                    .pointerInput(sideMarginPx, topSafePx, bottomSafePx) {
                        var dragX = 0f
                        var dragY = 0f
                        detectDragGestures(
                            onDragStart = {
                                isDraggingToolbar = true
                                dragX = toolbarXAnim.value
                                dragY = toolbarYAnim.value
                            },
                            onDragEnd = { isDraggingToolbar = false },
                            onDragCancel = { isDraggingToolbar = false },
                            onDrag = { change, dragAmount ->
                                change.consume()
                                val maxX = (latestWidth - latestToolbarWidth - sideMarginPx).coerceAtLeast(sideMarginPx)
                                val maxY = (latestHeight - latestToolbarHeight - bottomSafePx).coerceAtLeast(topSafePx)
                                dragX = FloatingDockMath.clampAxis(dragX + dragAmount.x, sideMarginPx, maxX)
                                dragY = FloatingDockMath.clampAxis(dragY + dragAmount.y, topSafePx, maxY)
                                toolbarDraggedHorizontally = true
                                val travelY = (maxY - topSafePx).coerceAtLeast(1f)
                                yFraction = ((dragY - topSafePx) / travelY).coerceIn(0f, 1f)
                                scope.launch {
                                    toolbarXAnim.snapTo(dragX)
                                    toolbarYAnim.snapTo(dragY)
                                }
                            },
                        )
                    },
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (showResolution) {
                        Text(
                            text = "${state.monitorVideoWidth}×${state.monitorVideoHeight}",
                            style = MaterialTheme.typography.labelMedium,
                            color = Color.White,
                            modifier = Modifier.padding(start = 6.dp, end = 4.dp),
                        )
                    }
                    Row(
                        modifier = Modifier
                            .weight(1f, fill = false)
                            .horizontalScroll(
                                state = rowScrollState,
                                enabled = rowScrollState.maxValue > 0,
                            ),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(1.dp),
                    ) {
                        IconButton(onClick = onToggleOrientation, modifier = btnMod) {
                            Icon(Icons.Rounded.ScreenRotation, contentDescription = "Rotar", tint = Color.White, modifier = iconMod)
                        }
                        IconButton(onClick = { onSetKeyboardOpen(!state.monitorKeyboardOpen) }, modifier = btnMod) {
                            Icon(
                                Icons.Rounded.Keyboard,
                                contentDescription = "Teclado",
                                tint = if (state.monitorKeyboardOpen) MaterialTheme.colorScheme.primary else Color.White,
                                modifier = iconMod,
                            )
                        }
                        IconButton(onClick = { onSetTouchClick(!state.monitorTouchClickEnabled) }, modifier = btnMod) {
                            Icon(
                                Icons.Rounded.TouchApp,
                                contentDescription = "Clic táctil",
                                tint = if (state.monitorTouchClickEnabled) MaterialTheme.colorScheme.primary else Color.White,
                                modifier = iconMod,
                            )
                        }
                        IconButton(onClick = onToggleMic, modifier = btnMod) {
                            Icon(
                                if (state.micActive) Icons.Rounded.Mic else Icons.Rounded.MicOff,
                                contentDescription = "Micrófono",
                                tint = if (state.micActive) MaterialTheme.colorScheme.primary else Color.White,
                                modifier = iconMod,
                            )
                        }
                        IconButton(onClick = onToggleSpeaker, modifier = btnMod) {
                            Icon(
                                if (state.speakerActive) Icons.AutoMirrored.Rounded.VolumeUp else Icons.AutoMirrored.Rounded.VolumeOff,
                                contentDescription = "Parlante",
                                tint = if (state.speakerActive) MaterialTheme.colorScheme.primary else Color.White,
                                modifier = iconMod,
                            )
                        }
                        IconButton(onClick = onEnterPip, modifier = btnMod) {
                            Icon(Icons.Rounded.PictureInPictureAlt, contentDescription = "PiP", tint = Color.White, modifier = iconMod)
                        }
                        IconButton(onClick = minimizeToEdge, modifier = btnMod) {
                            Icon(Icons.Rounded.Remove, contentDescription = "Minimizar herramientas", tint = Color.White, modifier = iconMod)
                        }
                        IconButton(onClick = { onSetExpanded(false) }, modifier = btnMod) {
                            Icon(Icons.Rounded.FullscreenExit, contentDescription = "Contraer", tint = Color.White, modifier = iconMod)
                        }
                        IconButton(onClick = onDisconnect, modifier = btnMod) {
                            Icon(Icons.Rounded.Close, contentDescription = "Desconectar", tint = Color(0xFFFF6B81), modifier = iconMod)
                        }
                    }
                    Icon(
                        imageVector = Icons.Rounded.DragIndicator,
                        contentDescription = "Mover barra",
                        tint = Color.White.copy(alpha = 0.7f),
                        modifier = Modifier
                            .padding(start = 2.dp, end = 4.dp)
                            .size(18.dp),
                    )
                }
            }
        } else {
            val handleShape = when {
                isDraggingHandle -> RoundedCornerShape(18.dp)
                dockedRight -> RoundedCornerShape(
                    topStart = 18.dp,
                    bottomStart = 18.dp,
                    topEnd = 0.dp,
                    bottomEnd = 0.dp,
                )
                else -> RoundedCornerShape(
                    topStart = 0.dp,
                    bottomStart = 0.dp,
                    topEnd = 18.dp,
                    bottomEnd = 18.dp,
                )
            }
            val bgAlpha by animateFloatAsState(
                targetValue = if (isDraggingHandle) 0.68f else 0.32f,
                label = "dockHandleBgAlpha",
            )
            val contentAlpha by animateFloatAsState(
                targetValue = if (isDraggingHandle) 0.96f else 0.72f,
                label = "dockHandleContentAlpha",
            )
            val hasActiveToggle = state.micActive || state.speakerActive || state.monitorTouchClickEnabled

            Surface(
                onClick = restoreFromEdge,
                shape = handleShape,
                color = Color.Black.copy(alpha = bgAlpha),
                contentColor = Color.White.copy(alpha = contentAlpha),
                border = BorderStroke(
                    1.dp,
                    Color.White.copy(alpha = if (isDraggingHandle) 0.42f else 0.20f),
                ),
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .offset {
                        IntOffset(
                            handleXAnim.value.roundToInt(),
                            handleYAnim.value.roundToInt(),
                        )
                    }
                    .width(handleWidthDp)
                    .height(handleHeightDp)
                    .pointerInput(handleWidthPx, handleHeightPx, handleTopSafePx, handleBottomSafePx) {
                        var dragX = 0f
                        var dragY = 0f
                        val finishDrag = {
                            isDraggingHandle = false
                            val centerX = dragX + handleWidthPx / 2f
                            val snapRight = FloatingDockMath.shouldDockRight(centerX, latestWidth)
                            dockedRight = snapRight
                            hasBeenDocked = true
                            val targetX = FloatingDockMath.dockedHandleX(snapRight, latestWidth, handleWidthPx)
                            scope.launch {
                                handleXAnim.animateTo(
                                    targetValue = targetX,
                                    animationSpec = spring(
                                        dampingRatio = Spring.DampingRatioMediumBouncy,
                                        stiffness = Spring.StiffnessMedium,
                                    ),
                                )
                            }
                        }
                        detectDragGestures(
                            onDragStart = {
                                isDraggingHandle = true
                                dragX = handleXAnim.value
                                dragY = handleYAnim.value
                            },
                            onDragEnd = { finishDrag() },
                            onDragCancel = { finishDrag() },
                            onDrag = { change, dragAmount ->
                                change.consume()
                                val maxX = (latestWidth - handleWidthPx).coerceAtLeast(0f)
                                val maxY = (latestHeight - handleHeightPx - handleBottomSafePx).coerceAtLeast(handleTopSafePx)
                                dragX = FloatingDockMath.clampAxis(dragX + dragAmount.x, 0f, maxX)
                                dragY = FloatingDockMath.clampAxis(dragY + dragAmount.y, handleTopSafePx, maxY)
                                val travelY = (maxY - handleTopSafePx).coerceAtLeast(1f)
                                yFraction = ((dragY - handleTopSafePx) / travelY).coerceIn(0f, 1f)
                                scope.launch {
                                    handleXAnim.snapTo(dragX)
                                    handleYAnim.snapTo(dragY)
                                }
                            },
                        )
                    },
            ) {
                Column(
                    modifier = Modifier.fillMaxSize(),
                    verticalArrangement = Arrangement.Center,
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Icon(
                        imageVector = if (dockedRight) Icons.Rounded.ChevronLeft else Icons.Rounded.ChevronRight,
                        contentDescription = "Mostrar herramientas",
                        tint = Color.White.copy(alpha = contentAlpha),
                        modifier = Modifier.size(18.dp),
                    )
                    if (hasActiveToggle) {
                        Spacer(Modifier.height(4.dp))
                        Box(
                            modifier = Modifier
                                .size(5.dp)
                                .clip(CircleShape)
                                .background(MaterialTheme.colorScheme.primary.copy(alpha = contentAlpha)),
                        )
                    }
                }
            }
        }

        if (!minimized && state.monitorKeyboardOpen) {
            Surface(
                shape = RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
                color = MaterialTheme.colorScheme.surface.copy(alpha = 0.96f),
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth(),
            ) {
                RemoteKeyboardPanel(
                    onSendText = onSendText,
                    onSendKey = onSendKey,
                    onClose = { onSetKeyboardOpen(false) },
                    modifier = Modifier.padding(12.dp),
                )
            }
        }
    }
}

@Composable
private fun MonitorConnectionCard(
    state: SynapseUiState,
    onScanQr: () -> Unit,
    onScanLan: () -> Unit,
    onCheckPc: (String) -> Unit,
    onRevokePairing: () -> Unit,
    onSelectTransport: (MonitorTransport) -> Unit,
) {
    var addressInput by remember { mutableStateOf(state.settings.pcAddress) }
    var expanded by remember(state.monitorActive) { mutableStateOf(!state.monitorActive) }

    LaunchedEffect(state.settings.pcAddress) {
        if (state.settings.pcAddress.isNotBlank() &&
            (addressInput.isBlank() || state.discoveredPcs.any { it.baseUrl == state.settings.pcAddress })
        ) {
            addressInput = state.settings.pcAddress
        }
    }

    Card(
        shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLowest),
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f)),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "Conexión con tu PC (USB / Wi-Fi)",
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.Bold,
                    )
                    Text(
                        text = "${state.pcStatusText} · ${if (state.settings.monitorTransport == MonitorTransport.USB) "USB" else "Wi-Fi LAN"}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                IconButton(onClick = { expanded = !expanded }) {
                    Icon(
                        imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                        contentDescription = if (expanded) "Ocultar conexión" else "Configurar conexión",
                    )
                }
            }

            AnimatedVisibility(visible = expanded) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Button(
                        onClick = onScanQr,
                        enabled = !state.busy,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Icon(Icons.Rounded.QrCodeScanner, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text("Escanear QR del PC")
                    }
                    OutlinedTextField(
                        value = addressInput,
                        onValueChange = { addressInput = it },
                        modifier = Modifier.fillMaxWidth(),
                        label = { Text("Dirección IP del PC") },
                        placeholder = { Text("http://192.168.1.121:49295") },
                        singleLine = true,
                    )
                    if (state.discoveredPcs.isNotEmpty()) {
                        Text(
                            text = "Detectados en tu red local:",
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
                            Icon(Icons.Rounded.Refresh, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(if (state.scanningLan) "Buscando…" else "Buscar en red")
                        }
                        OutlinedButton(
                            enabled = !state.busy,
                            onClick = { onCheckPc(addressInput) },
                        ) {
                            Text("Probar conexión")
                        }
                        if (state.isPaired) {
                            OutlinedButton(
                                enabled = !state.busy,
                                onClick = onRevokePairing,
                            ) {
                                Text("Desvincular")
                            }
                        }
                    }
                    Text(
                        text = "Transporte del monitor",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilterChip(
                            selected = state.settings.monitorTransport == MonitorTransport.WIFI,
                            onClick = { onSelectTransport(MonitorTransport.WIFI) },
                            label = { Text("Wi-Fi LAN") },
                            leadingIcon = {
                                Icon(Icons.Rounded.Wifi, contentDescription = null, modifier = Modifier.size(16.dp))
                            },
                        )
                        FilterChip(
                            selected = state.settings.monitorTransport == MonitorTransport.USB,
                            onClick = { onSelectTransport(MonitorTransport.USB) },
                            label = { Text("USB (adb reverse)") },
                            leadingIcon = {
                                Icon(Icons.Rounded.Usb, contentDescription = null, modifier = Modifier.size(16.dp))
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
internal fun MonitorVideoSurface(
    aspect: Float,
    videoWidth: Int,
    videoHeight: Int,
    touchClickEnabled: Boolean,
    onAttachSurface: (Surface?) -> Unit,
    onDetachSurface: (Surface) -> Unit = { onAttachSurface(null) },
    onTapCanvas: (Float, Float, Boolean) -> Unit,
    onSendTouch: (List<TouchContact>) -> Unit,
    onToggleControls: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .aspectRatio(aspect)
            .pointerInput(touchClickEnabled) {
                if (!touchClickEnabled) {
                    detectTapGestures(onTap = { onToggleControls() })
                    return@pointerInput
                }
                // Pantalla táctil real: cada dedo (hasta 10) viaja como contacto DOWN/UPDATE/UP.
                val slots = HashMap<Long, Int>()
                fun norm(change: PointerInputChange): Pair<Int, Int> {
                    val w = size.width.coerceAtLeast(1).toFloat()
                    val h = size.height.coerceAtLeast(1).toFloat()
                    val x = (change.position.x / w).coerceIn(0f, 1f) * 65535f
                    val y = (change.position.y / h).coerceIn(0f, 1f) * 65535f
                    return x.toInt() to y.toInt()
                }
                try {
                    awaitPointerEventScope {
                        while (true) {
                            val event = awaitPointerEvent(PointerEventPass.Main)
                            val frame = ArrayList<TouchContact>(event.changes.size)
                            for (change in event.changes) {
                                val key = change.id.value
                                when {
                                    change.changedToDown() -> {
                                        val slot = (0..9).firstOrNull { it !in slots.values } ?: continue
                                        slots[key] = slot
                                        val (x, y) = norm(change)
                                        frame.add(TouchContact(slot, StreamInputProtocol.TOUCH_ACTION_DOWN, x, y))
                                        change.consume()
                                    }
                                    change.changedToUp() -> {
                                        val slot = slots.remove(key) ?: continue
                                        val (x, y) = norm(change)
                                        frame.add(TouchContact(slot, StreamInputProtocol.TOUCH_ACTION_UP, x, y))
                                        change.consume()
                                    }
                                    change.pressed && change.positionChanged() -> {
                                        val slot = slots[key] ?: continue
                                        val (x, y) = norm(change)
                                        frame.add(TouchContact(slot, StreamInputProtocol.TOUCH_ACTION_UPDATE, x, y))
                                        change.consume()
                                    }
                                }
                            }
                            if (frame.isNotEmpty()) onSendTouch(frame)
                        }
                    }
                } finally {
                    if (slots.isNotEmpty()) {
                        onSendTouch(
                            slots.values.map { TouchContact(it, StreamInputProtocol.TOUCH_ACTION_CANCEL, 0, 0) },
                        )
                    }
                }
            },
    ) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                SurfaceView(ctx).apply {
                    keepScreenOn = true
                    if (videoWidth > 32 && videoHeight > 32) {
                        holder.setFixedSize(videoWidth, videoHeight)
                    }
                    holder.addCallback(object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) {
                            onAttachSurface(holder.surface)
                        }

                        override fun surfaceChanged(
                            holder: SurfaceHolder,
                            format: Int,
                            width: Int,
                            height: Int,
                        ) {
                            onAttachSurface(holder.surface)
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            onDetachSurface(holder.surface)
                        }
                    })
                }
            },
            update = { view ->
                if (videoWidth > 32 && videoHeight > 32) {
                    view.holder.setFixedSize(videoWidth, videoHeight)
                }
            },
        )
    }
}

@Composable
internal fun RemoteKeyboardPanel(
    onSendText: (String) -> Unit,
    onSendKey: (Int, Int) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val focusRequester = remember { FocusRequester() }
    val keyboardController = LocalSoftwareKeyboardController.current
    // Mantenemos el texto visible sin reiniciar TextFieldValue para no romper composición IME ni dictado por voz.
    var fieldValue by remember {
        mutableStateOf(TextFieldValue(text = "", selection = TextRange(0)))
    }
    var lastSentText by remember { mutableStateOf("") }

    LaunchedEffect(Unit) {
        runCatching {
            focusRequester.requestFocus()
            keyboardController?.show()
        }
    }

    val quickKeys = remember {
        listOf(
            "Ctrl+V" to (StreamInputProtocol.VK_V to StreamInputProtocol.MOD_CTRL),
            "Ctrl+X" to (StreamInputProtocol.VK_X to StreamInputProtocol.MOD_CTRL),
            "Ctrl+Z" to (StreamInputProtocol.VK_Z to StreamInputProtocol.MOD_CTRL),
            "Ctrl+C" to (StreamInputProtocol.VK_C to StreamInputProtocol.MOD_CTRL),
            "Ctrl+Y" to (StreamInputProtocol.VK_Y to StreamInputProtocol.MOD_CTRL),
            "Ctrl+A" to (StreamInputProtocol.VK_A to StreamInputProtocol.MOD_CTRL),
            "Esc" to (StreamInputProtocol.VK_ESCAPE to 0),
            "Tab" to (StreamInputProtocol.VK_TAB to 0),
            "⌫" to (StreamInputProtocol.VK_BACK to 0),
            "Enter" to (StreamInputProtocol.VK_RETURN to 0),
            "←" to (StreamInputProtocol.VK_LEFT to 0),
            "↑" to (StreamInputProtocol.VK_UP to 0),
            "↓" to (StreamInputProtocol.VK_DOWN to 0),
            "→" to (StreamInputProtocol.VK_RIGHT to 0),
            "Win" to (StreamInputProtocol.VK_LWIN to 0),
            "Supr" to (StreamInputProtocol.VK_DELETE to 0),
        )
    }

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            quickKeys.forEach { (label, pair) ->
                AssistChip(
                    onClick = { onSendKey(pair.first, pair.second) },
                    label = { Text(label) },
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            OutlinedTextField(
                value = fieldValue,
                onValueChange = { next ->
                    val diff = StreamInputProtocol.computeTextDiff(lastSentText, next.text)
                    repeat(diff.backspaces) {
                        onSendKey(StreamInputProtocol.VK_BACK, 0)
                    }
                    if (diff.insertion.isNotEmpty()) {
                        val parts = diff.insertion.split('\n')
                        parts.forEachIndexed { idx, part ->
                            if (part.isNotEmpty()) onSendText(part)
                            if (idx < parts.lastIndex) onSendKey(StreamInputProtocol.VK_RETURN, 0)
                        }
                    }
                    lastSentText = next.text
                    fieldValue = next
                },
                modifier = Modifier
                    .weight(1f)
                    .focusRequester(focusRequester),
                label = { Text("Texto enviado al PC en tiempo real") },
                placeholder = { Text("Escribe o dicta aquí…") },
                maxLines = 2,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(
                    onSend = {
                        onSendKey(StreamInputProtocol.VK_RETURN, 0)
                        lastSentText = ""
                        fieldValue = TextFieldValue(text = "", selection = TextRange(0))
                    },
                ),
            )
            if (fieldValue.text.isNotEmpty()) {
                TextButton(
                    onClick = {
                        lastSentText = ""
                        fieldValue = TextFieldValue(text = "", selection = TextRange(0))
                    },
                ) {
                    Text("Limpiar")
                }
            }
            IconButton(
                onClick = {
                    keyboardController?.hide()
                    onClose()
                },
            ) {
                Icon(Icons.Rounded.Close, contentDescription = "Cerrar teclado")
            }
        }
    }
}
