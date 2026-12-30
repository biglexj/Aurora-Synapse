package com.biglexj.synapse

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Rational
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Apps
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.Monitor
import androidx.compose.material.icons.rounded.PictureInPictureAlt
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.biglexj.synapse.ui.SynapseUiState
import com.biglexj.synapse.ui.SynapseViewModel
import com.biglexj.synapse.ui.screens.DispatchScreen
import com.biglexj.synapse.ui.screens.HomeScreen
import com.biglexj.synapse.ui.screens.MobileSettingsTab
import com.biglexj.synapse.ui.screens.MonitorScreen
import com.biglexj.synapse.ui.screens.SettingsScreen
import com.biglexj.synapse.ui.theme.SynapseTheme
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning

private enum class SynapseRoute(val label: String) {
    HOME("Inicio"),
    APPS("Apps"),
    SETTINGS("Ajustes"),
}

class MainActivity : ComponentActivity() {
    private val viewModel: SynapseViewModel by viewModels()
    private var isInPipState by mutableStateOf(false)
    private var forceLandscape by mutableStateOf(false)
    private val screenCaptureCallback: Any? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
        Activity.ScreenCaptureCallback {
            viewModel.onScreenCaptured()
        }
    } else {
        null
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        isInPipState = isInPictureInPictureMode
        handleIncomingIntent(intent)

        setContent {
            val state by viewModel.state.collectAsStateWithLifecycle()

            LaunchedEffect(state.monitorActive, state.monitorVideoWidth, state.monitorVideoHeight) {
                updatePipParams(
                    active = state.monitorActive,
                    videoW = state.monitorVideoWidth,
                    videoH = state.monitorVideoHeight,
                )
            }

            LaunchedEffect(state.monitorExpanded, isInPipState) {
                setImmersiveSystemBars(immersive = state.monitorExpanded || isInPipState)
                if (state.monitorExpanded && !isInPipState) {
                    forceLandscape = true
                    requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                } else if (forceLandscape || requestedOrientation != ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED) {
                    forceLandscape = false
                    requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
                }
            }

            SynapseTheme(
                family = state.settings.themeFamily,
                mode = state.settings.themeMode,
            ) {
                SynapseRoot(
                    state = state,
                    isInPipMode = isInPipState,
                    viewModel = viewModel,
                    onScanQr = ::launchQrScanner,
                    onToggleOrientation = ::toggleOrientation,
                    onEnterPip = {
                        enterMonitorPip(
                            videoW = state.monitorVideoWidth,
                            videoH = state.monitorVideoHeight,
                        )
                    },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingIntent(intent)
    }

    override fun onStart() {
        super.onStart()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            (screenCaptureCallback as? Activity.ScreenCaptureCallback)?.let { cb ->
                runCatching { registerScreenCaptureCallback(mainExecutor, cb) }
            }
        }
    }

    override fun onStop() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            (screenCaptureCallback as? Activity.ScreenCaptureCallback)?.let { cb ->
                runCatching { unregisterScreenCaptureCallback(cb) }
            }
        }
        super.onStop()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            viewModel.onAppWindowFocusGained()
        }
    }

    override fun onPictureInPictureModeChanged(
        isInPictureInPictureMode: Boolean,
        newConfig: Configuration,
    ) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        isInPipState = isInPictureInPictureMode
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        val s = viewModel.state.value
        if (s.monitorActive && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            enterMonitorPip(s.monitorVideoWidth, s.monitorVideoHeight)
        }
    }

    private fun safePipAspectRatio(videoW: Int, videoH: Int): Rational {
        val w = videoW.coerceAtLeast(1).toFloat()
        val h = videoH.coerceAtLeast(1).toFloat()
        val clamped = (w / h).coerceIn(0.45f, 2.35f)
        val num = (clamped * 1000f).toInt().coerceAtLeast(1)
        return Rational(num, 1000)
    }

    private fun buildPipParams(active: Boolean, videoW: Int, videoH: Int): PictureInPictureParams {
        val builder = PictureInPictureParams.Builder()
            .setAspectRatio(safePipAspectRatio(videoW, videoH))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setAutoEnterEnabled(active)
            builder.setSeamlessResizeEnabled(true)
        }
        return builder.build()
    }

    private fun updatePipParams(active: Boolean, videoW: Int, videoH: Int) {
        runCatching {
            setPictureInPictureParams(buildPipParams(active, videoW, videoH))
        }
    }

    private fun enterMonitorPip(videoW: Int, videoH: Int) {
        runCatching {
            enterPictureInPictureMode(buildPipParams(true, videoW, videoH))
        }
    }

    private fun toggleOrientation() {
        forceLandscape = !forceLandscape
        requestedOrientation = if (forceLandscape) {
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        } else {
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT
        }
    }

    private fun setImmersiveSystemBars(immersive: Boolean) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (immersive) {
            controller.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            controller.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        intent.getStringExtra("remote_action")?.takeIf { it.isNotBlank() }?.let { action ->
            intent.removeExtra("remote_action")
            viewModel.handleRemoteCommandFromPc(action)
        }
        when (intent.action) {
            Intent.ACTION_SEND -> {
                if (intent.type?.startsWith("image/", ignoreCase = true) == true) {
                    val sharedUri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                    } else {
                        @Suppress("DEPRECATION")
                        intent.getParcelableExtra(Intent.EXTRA_STREAM)
                    } ?: intent.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
                    if (sharedUri != null) {
                        viewModel.onIncomingSharedImage(sharedUri)
                    }
                } else {
                    intent.getStringExtra(Intent.EXTRA_TEXT)?.let { viewModel.onIncomingShare(it) }
                }
            }
            Intent.ACTION_VIEW -> {
                val uri = intent.data?.toString() ?: return
                if (uri.startsWith("aurora-synapse://pair")) {
                    viewModel.handlePairingQr(uri)
                }
            }
        }
    }

    private fun launchQrScanner() {
        val options = GmsBarcodeScannerOptions.Builder()
            .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
            .enableAutoZoom()
            .build()
        GmsBarcodeScanning.getClient(this, options)
            .startScan()
            .addOnSuccessListener { barcode ->
                val raw = barcode.rawValue
                if (raw.isNullOrBlank()) {
                    viewModel.setFeedback("El código QR está vacío.", true)
                } else {
                    viewModel.handlePairingQr(raw)
                }
            }
            .addOnFailureListener {
                viewModel.setFeedback(
                    "No se pudo abrir el escáner QR. Verifica Google Play Services.",
                    true,
                )
            }
    }
}

@Composable
private fun SynapseRoot(
    state: SynapseUiState,
    isInPipMode: Boolean,
    viewModel: SynapseViewModel,
    onScanQr: () -> Unit,
    onToggleOrientation: () -> Unit,
    onEnterPip: () -> Unit,
) {
    var currentRoute by rememberSaveable { mutableStateOf(SynapseRoute.HOME) }
    var settingsTab by rememberSaveable { mutableStateOf(MobileSettingsTab.GENERAL) }

    // Si llega contenido compartido desde otra app, saltamos a la página de Apps.
    LaunchedEffect(state.inputText) {
        if (state.inputText.isNotBlank() && state.feedback == "Enlace o texto recibido desde Compartir.") {
            currentRoute = SynapseRoute.APPS
        }
    }

    // En modo PiP o monitor expandido mostramos directamente el lienzo sin barras de navegación.
    if (isInPipMode || state.monitorExpanded) {
        MonitorScreen(
            state = state,
            isInPipMode = isInPipMode,
            onScanQr = onScanQr,
            onScanLan = { viewModel.scanLocalNetwork(silent = false) },
            onCheckPc = viewModel::checkPcConnection,
            onRevokePairing = viewModel::revokePairing,
            onSelectTransport = viewModel::setMonitorTransport,
            onConnect = viewModel::connectMonitor,
            onDisconnect = viewModel::disconnectMonitor,
            onAttachSurface = viewModel::attachMonitorSurface,
            onDetachSurface = viewModel::detachMonitorSurface,
            onSetExpanded = viewModel::setMonitorExpanded,
            onSetKeyboardOpen = viewModel::setMonitorKeyboardOpen,
            onSetTouchClick = viewModel::setMonitorTouchClickEnabled,
            onToggleOrientation = onToggleOrientation,
            onEnterPip = onEnterPip,
            onToggleMic = viewModel::togglePhoneMic,
            onToggleSpeaker = viewModel::togglePcSpeaker,
            onSendText = viewModel::sendRemoteText,
            onSendKey = viewModel::sendRemoteKey,
            onSendTap = viewModel::sendRemoteTap,
            onSendTouch = viewModel::sendRemoteTouch,
            modifier = Modifier.fillMaxSize(),
        )
        return
    }

    Scaffold(
        topBar = {
            if (state.monitorActive && currentRoute != SynapseRoute.HOME) {
                Surface(
                    color = MaterialTheme.colorScheme.background,
                    contentColor = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { currentRoute = SynapseRoute.HOME },
                ) {
                    Column(modifier = Modifier.fillMaxWidth()) {
                        Row(
                            modifier = Modifier
                                .statusBarsPadding()
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier.weight(1f),
                            ) {
                                Icon(
                                    Icons.Rounded.Monitor,
                                    contentDescription = null,
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.size(16.dp),
                                )
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    text = "Monitor activo · Toca para volver",
                                    style = MaterialTheme.typography.labelMedium,
                                    fontWeight = FontWeight.SemiBold,
                                )
                            }
                            IconButton(
                                onClick = {
                                    currentRoute = SynapseRoute.HOME
                                    onEnterPip()
                                },
                                modifier = Modifier.size(28.dp),
                            ) {
                                Icon(
                                    Icons.Rounded.PictureInPictureAlt,
                                    contentDescription = "PiP",
                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                        }
                        HorizontalDivider(
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
                        )
                    }
                }
            }
        },
        bottomBar = {
            NavigationBar {
                NavigationBarItem(
                    selected = currentRoute == SynapseRoute.HOME,
                    onClick = { currentRoute = SynapseRoute.HOME },
                    icon = { Icon(Icons.Rounded.Home, contentDescription = null) },
                    label = { Text(SynapseRoute.HOME.label) },
                )
                NavigationBarItem(
                    selected = currentRoute == SynapseRoute.APPS,
                    onClick = { currentRoute = SynapseRoute.APPS },
                    icon = { Icon(Icons.Rounded.Apps, contentDescription = null) },
                    label = { Text(SynapseRoute.APPS.label) },
                )
                NavigationBarItem(
                    selected = currentRoute == SynapseRoute.SETTINGS,
                    onClick = { currentRoute = SynapseRoute.SETTINGS },
                    icon = { Icon(Icons.Rounded.Settings, contentDescription = null) },
                    label = { Text(SynapseRoute.SETTINGS.label) },
                )
            }
        },
    ) { innerPadding ->
        Column(modifier = Modifier.padding(innerPadding)) {
            when (currentRoute) {
                SynapseRoute.HOME -> HomeScreen(
                    state = state,
                    onOpenConnectionsSettings = {
                        settingsTab = MobileSettingsTab.CONNECTIONS
                        currentRoute = SynapseRoute.SETTINGS
                    },
                    onDisconnectSession = viewModel::disconnectPcSession,
                    onReconnectSession = viewModel::reconnectPcSession,
                    onSelectDiscoveredPc = viewModel::selectDiscoveredPc,
                    onConnectMonitor = viewModel::connectMonitor,
                    onDisconnectMonitor = viewModel::disconnectMonitor,
                    onAttachSurface = viewModel::attachMonitorSurface,
                    onDetachSurface = viewModel::detachMonitorSurface,
                    onSetExpanded = viewModel::setMonitorExpanded,
                    onSetKeyboardOpen = viewModel::setMonitorKeyboardOpen,
                    onSetTouchClick = viewModel::setMonitorTouchClickEnabled,
                    onEnterPip = onEnterPip,
                    onToggleMirrorOnPc = viewModel::togglePhoneMirrorOnPc,
                    onToggleMic = viewModel::togglePhoneMic,
                    onToggleSpeaker = viewModel::togglePcSpeaker,
                    onToggleWebcam = viewModel::toggleWebcam,
                    onSwitchWebcamFacing = viewModel::switchWebcamFacing,
                    onSetWebcamResolution = viewModel::setWebcamResolution,
                    onAttachWebcamPreviewSurface = viewModel::attachWebcamPreviewSurface,
                    onSetClipboardSyncEnabled = viewModel::setClipboardSyncEnabled,
                    onSendText = viewModel::sendRemoteText,
                    onSendKey = viewModel::sendRemoteKey,
                    onSendTap = viewModel::sendRemoteTap,
                    onSendTouch = viewModel::sendRemoteTouch,
                    modifier = Modifier.fillMaxSize(),
                )
                SynapseRoute.APPS -> DispatchScreen(
                    state = state,
                    onInputChange = viewModel::onInputChange,
                    onTargetChange = viewModel::selectTarget,
                    onDispatchApp = { app, useInput -> viewModel.dispatchToApp(app, useInput) },
                    onClearFeedback = viewModel::clearFeedback,
                    modifier = Modifier.fillMaxSize(),
                )
                SynapseRoute.SETTINGS -> SettingsScreen(
                    state = state,
                    selectedTab = settingsTab,
                    onSelectTab = { settingsTab = it },
                    onScanQr = onScanQr,
                    onPairWithCode = { code, addr -> viewModel.pairWithCode(code, addr) },
                    onScanLan = { viewModel.scanLocalNetwork(silent = false) },
                    onCheckPc = viewModel::checkPcConnection,
                    onRevokePairing = viewModel::revokePairing,
                    onSelectTransport = viewModel::setMonitorTransport,
                    onThemeFamilyChange = viewModel::setThemeFamily,
                    onThemeModeChange = viewModel::setThemeMode,
                    onAutoKeyboardOnTextTapChange = viewModel::setAutoKeyboardOnTextTap,
                    onTouchClickChange = viewModel::setMonitorTouchClickEnabled,
                    onClipboardSyncChange = viewModel::setClipboardSyncEnabled,
                    onWebcamResolutionChange = viewModel::setWebcamResolution,
                    onWebcamFrontFacingChange = { front ->
                        if (state.settings.webcamFrontFacing != front) {
                            viewModel.switchWebcamFacing()
                        }
                    },
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
    }
}
