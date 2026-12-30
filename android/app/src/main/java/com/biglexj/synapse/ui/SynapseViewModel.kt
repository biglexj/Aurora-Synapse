package com.biglexj.synapse.ui

import android.Manifest
import android.app.Application
import android.content.BroadcastReceiver
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.BatteryManager
import androidx.core.content.ContextCompat
import android.hardware.display.DisplayManager
import android.os.Build
import android.view.Display
import android.view.Surface
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.biglexj.synapse.core.AppLauncher
import com.biglexj.synapse.core.ConnectionErrorFormatter
import com.biglexj.synapse.core.DiscoveredPc
import com.biglexj.synapse.core.EcosystemApp
import com.biglexj.synapse.core.EcosystemCatalog
import com.biglexj.synapse.core.IntentClassification
import com.biglexj.synapse.core.LanSubnetScanner
import com.biglexj.synapse.core.MonitorTransport
import com.biglexj.synapse.core.PeerCredentialStore
import com.biglexj.synapse.core.PreferencesStore
import com.biglexj.synapse.core.SynapseLanClient
import com.biglexj.synapse.core.SynapseLanParser
import com.biglexj.synapse.core.ThemeFamily
import com.biglexj.synapse.core.ThemeMode
import com.biglexj.synapse.core.UdpBeaconListener
import com.biglexj.synapse.core.UserSettings
import com.biglexj.synapse.core.WebcamResolution
import com.biglexj.synapse.monitor.ClipboardSyncClient
import com.biglexj.synapse.monitor.H264SurfaceDecoder
import com.biglexj.synapse.monitor.MonitorStreamClient
import com.biglexj.synapse.monitor.PcSpeakerReceiver
import com.biglexj.synapse.monitor.PhoneDisplaySpec
import com.biglexj.synapse.monitor.PhoneMicStreamer
import com.biglexj.synapse.monitor.PhoneWebcamStreamer
import com.biglexj.synapse.monitor.SCREEN_STREAM_PORT
import com.biglexj.synapse.monitor.StreamInputProtocol
import com.biglexj.synapse.monitor.TextFocusWatcher
import com.biglexj.synapse.monitor.TouchContact
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class DispatchTarget {
    PC,
    PHONE,
}

data class SynapseUiState(
    val settings: UserSettings = UserSettings(),
    val inputText: String = "",
    val classification: IntentClassification? = null,
    val target: DispatchTarget = DispatchTarget.PC,
    val isPaired: Boolean = false,
    val pcStatusText: String = "Buscando PC en red local…",
    val discoveredPcs: List<DiscoveredPc> = emptyList(),
    val scanningLan: Boolean = false,
    val busy: Boolean = false,
    val feedback: String? = null,
    val feedbackIsError: Boolean = false,
    val monitorActive: Boolean = false,
    val monitorStatusText: String = "Desconectado",
    val monitorErrorText: String? = null,
    val monitorHostInput: String = "",
    val monitorExpanded: Boolean = false,
    val monitorKeyboardOpen: Boolean = false,
    val monitorTouchClickEnabled: Boolean = true,
    val monitorVideoWidth: Int = 16,
    val monitorVideoHeight: Int = 9,
    val micActive: Boolean = false,
    val micLevel: Float = 0f,
    val speakerActive: Boolean = false,
    val audioStatusText: String? = null,
    val mirrorOnPcActive: Boolean = false,
    val mirrorBusy: Boolean = false,
    val pcWallpaper: ImageBitmap? = null,
    val sessionDisconnected: Boolean = false,
    val clipboardSyncConnected: Boolean = false,
    val clipboardLastActivity: String? = null,
    val webcamActive: Boolean = false,
    val webcamStatusText: String? = null,
    val webcamErrorText: String? = null,
    val webcamFps: Int = 0,
    val webcamWidth: Int = 1920,
    val webcamHeight: Int = 1080,
)

class SynapseViewModel(application: Application) : AndroidViewModel(application) {
    private val prefsStore = PreferencesStore(application)
    private val credentialStore = PeerCredentialStore(application)
    private val lanClient = SynapseLanClient()
    private val beaconListener = UdpBeaconListener(application)

    private val monitorDecoder = H264SurfaceDecoder()
    private val monitorClient = MonitorStreamClient()
    private val micStreamer = PhoneMicStreamer()
    private val speakerReceiver = PcSpeakerReceiver()
    private val textFocusWatcher = TextFocusWatcher()
    private val clipboardSyncClient = ClipboardSyncClient()
    private val webcamStreamer = PhoneWebcamStreamer()
    private var monitorJob: Job? = null
    private var focusWatchJob: Job? = null
    private var keyboardAutoOpened = false
    private var micJob: Job? = null
    private var speakerJob: Job? = null
    private var clipboardJob: Job? = null
    private var clipboardSyncHost: String? = null
    private var webcamJob: Job? = null
    private var wallpaperLoadedForUrl: String? = null
    private val clipboardManager: ClipboardManager? =
        application.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
    private val clipboardListener = ClipboardManager.OnPrimaryClipChangedListener {
        syncLocalClipboardToPc(retryDelaysMs = listOf(0L, 300L, 900L))
    }
    private val usbDisconnectReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val action = intent?.action ?: return
            val usbDisconnected = when (action) {
                Intent.ACTION_POWER_DISCONNECTED -> true
                "android.hardware.usb.action.USB_STATE" -> !intent.getBooleanExtra("connected", true)
                else -> false
            }
            if (usbDisconnected && _state.value.settings.monitorTransport == MonitorTransport.USB) {
                switchUsbToWifiFallback()
            }
        }
    }
    private var usbReceiverRegistered = false

    private val _state = MutableStateFlow(
        SynapseUiState(isPaired = credentialStore.loadToken() != null),
    )
    val state: StateFlow<SynapseUiState> = _state.asStateFlow()

    init {
        runCatching { clipboardManager?.addPrimaryClipChangedListener(clipboardListener) }
        registerUsbDisconnectWatcher()
        viewModelScope.launch {
            prefsStore.settingsFlow.collect { loaded ->
                val effective = if (loaded.monitorTransport == MonitorTransport.USB && !isUsbPhysicallyConnected()) {
                    viewModelScope.launch { prefsStore.setMonitorTransport(MonitorTransport.WIFI) }
                    loaded.copy(monitorTransport = MonitorTransport.WIFI)
                } else {
                    loaded
                }
                if (effective.pcAddress.isNotBlank()) {
                    loadPcWallpaperIfNeeded(effective.pcAddress)
                }
                _state.update { current ->
                    val paired = credentialStore.loadToken() != null && effective.pcAddress.isNotBlank()
                    val keepStatus = current.pcStatusText.startsWith("Conectado") ||
                        current.pcStatusText.startsWith("PC detectado") ||
                        current.pcStatusText.startsWith("Vinculado")
                    val hostCandidate = LanSubnetScanner.extractHostFromAddress(effective.pcAddress)
                    current.copy(
                        settings = effective,
                        isPaired = paired,
                        monitorHostInput = if (current.monitorHostInput.isBlank() && hostCandidate.isNotBlank()) {
                            hostCandidate
                        } else {
                            current.monitorHostInput
                        },
                        pcStatusText = when {
                            keepStatus -> current.pcStatusText
                            paired -> "Vinculado con ${effective.pcName.ifBlank { effective.pcAddress }}"
                            current.scanningLan -> "Buscando PC en red local…"
                            else -> "Sin vincular"
                        },
                    )
                }
                reconcileClipboardSyncConnection()
            }
        }
        viewModelScope.launch {
            beaconListener.listen { node ->
                onPcDiscovered(node, autoSelect = true)
            }
        }
        viewModelScope.launch {
            val initial = runCatching { prefsStore.settingsFlow.first() }.getOrDefault(UserSettings())
            scanLocalNetwork(silent = true, preferredAddress = initial.pcAddress)
        }
    }

    private fun onPcDiscovered(node: DiscoveredPc, autoSelect: Boolean) {
        var shouldAutoConnect = false
        _state.update { current ->
            val filtered = current.discoveredPcs.filterNot {
                it.address == node.address || it.deviceId.equals(node.deviceId, ignoreCase = true)
            }
            val updatedList = (filtered + node).sortedBy { it.deviceName }
            val currentAddr = current.settings.pcAddress.trim()
            if (autoSelect && (
                    currentAddr.isBlank() ||
                        currentAddr == node.baseUrl ||
                        current.pcStatusText == "Sin conexión" ||
                        current.pcStatusText == "Sin vincular" ||
                        current.pcStatusText == "Buscando PC en red local…" ||
                        current.pcStatusText == "Sin PC detectado en red local"
                    )
            ) {
                shouldAutoConnect = true
            }
            current.copy(
                discoveredPcs = updatedList,
                monitorHostInput = if (current.monitorHostInput.isBlank()) node.address else current.monitorHostInput,
            )
        }
        if (shouldAutoConnect) {
            autoApplyDiscoveredPc(node)
        }
        reconcileClipboardSyncConnection()
    }

    private fun autoApplyDiscoveredPc(node: DiscoveredPc) {
        viewModelScope.launch {
            val currentAddr = _state.value.settings.pcAddress.trim()
            val token = credentialStore.loadToken()

            if (currentAddr.isNotBlank() && currentAddr != node.baseUrl) {
                val oldHost = LanSubnetScanner.extractHostFromAddress(currentAddr)
                val oldAlive = withContext(Dispatchers.IO) {
                    oldHost.isNotEmpty() && LanSubnetScanner.probeHost(oldHost) != null
                }
                if (oldAlive) return@launch
            }

            prefsStore.setPcInfo(node.baseUrl, node.deviceName)
            loadPcWallpaperIfNeeded(node.baseUrl)
            _state.update { current ->
                current.copy(
                    monitorHostInput = if (current.monitorActive) current.monitorHostInput else node.address,
                )
            }

            if (!token.isNullOrBlank()) {
                val paired = withContext(Dispatchers.IO) {
                    lanClient.pairedStatus(node.baseUrl, token).getOrNull()
                }
                if (paired != null && paired.linked) {
                    _state.update {
                        it.copy(
                            isPaired = true,
                            mirrorOnPcActive = paired.mirrorActive,
                            pcStatusText = "Conectado con ${paired.pcName} (${node.address})",
                        )
                    }
                    return@launch
                }
            }

            _state.update {
                it.copy(
                    isPaired = false,
                    pcStatusText = "PC detectado: ${node.deviceName} (${node.address})",
                )
            }
        }
    }

    fun scanLocalNetwork(silent: Boolean = false, preferredAddress: String? = null) {
        if (_state.value.scanningLan) return
        viewModelScope.launch {
            _state.update {
                it.copy(
                    scanningLan = true,
                    pcStatusText = if (!silent || !it.isPaired) "Buscando PC en red local…" else it.pcStatusText,
                    feedback = if (silent) it.feedback else null,
                )
            }
            val preferred = preferredAddress ?: _state.value.settings.pcAddress
            val found = LanSubnetScanner.scan(
                preferredIp = preferred,
                onFound = { pc -> onPcDiscovered(pc, autoSelect = true) },
            )
            _state.update { current ->
                val fallbackStatus = when {
                    found.isNotEmpty() && current.pcStatusText == "Buscando PC en red local…" -> {
                        val first = found.first()
                        "PC detectado: ${first.deviceName} (${first.address})"
                    }
                    found.isEmpty() && current.pcStatusText == "Buscando PC en red local…" -> {
                        if (current.isPaired) {
                            "Vinculado (${current.settings.pcName.ifBlank { current.settings.pcAddress }})"
                        } else {
                            "Sin PC detectado en red local"
                        }
                    }
                    else -> current.pcStatusText
                }
                current.copy(
                    scanningLan = false,
                    pcStatusText = fallbackStatus,
                )
            }
            if (!silent) {
                if (found.isNotEmpty()) {
                    val first = found.first()
                    setFeedback(
                        "PC encontrado en red local: ${first.deviceName} (${first.address}).",
                        false,
                    )
                } else {
                    setFeedback(
                        "No se encontró Synapse abierto en la red Wi-Fi actual (:49295). Abre Synapse en tu PC.",
                        true,
                    )
                }
            }
        }
    }

    private fun loadPcWallpaperIfNeeded(baseUrl: String, force: Boolean = false) {
        val clean = baseUrl.trim()
        if (clean.isBlank()) return
        if (!force && wallpaperLoadedForUrl == clean && _state.value.pcWallpaper != null) return
        viewModelScope.launch {
            val bytes = withContext(Dispatchers.IO) {
                lanClient.fetchPcWallpaper(clean).getOrNull()
            } ?: return@launch
            val bitmap = withContext(Dispatchers.Default) {
                runCatching { BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap() }.getOrNull()
            } ?: return@launch
            wallpaperLoadedForUrl = clean
            _state.update { it.copy(pcWallpaper = bitmap) }
        }
    }

    fun selectDiscoveredPc(pc: DiscoveredPc) {
        _state.update { it.copy(monitorHostInput = pc.address) }
        viewModelScope.launch {
            prefsStore.setPcInfo(pc.baseUrl, pc.deviceName)
            loadPcWallpaperIfNeeded(pc.baseUrl, force = true)
            checkPcConnection(pc.baseUrl)
        }
    }

    // ── Sesión persistente de Monitor (PC -> Teléfono) ──

    fun onMonitorHostChange(value: String) {
        _state.update { it.copy(monitorHostInput = value) }
    }

    fun attachMonitorSurface(surface: Surface?) {
        monitorDecoder.attachSurface(surface)
    }

    fun detachMonitorSurface(surface: Surface) {
        monitorDecoder.detachSurface(surface)
    }

    fun setMonitorExpanded(expanded: Boolean) {
        _state.update {
            it.copy(
                monitorExpanded = expanded,
                monitorKeyboardOpen = if (!expanded) false else it.monitorKeyboardOpen,
            )
        }
    }

    fun setMonitorKeyboardOpen(open: Boolean) {
        keyboardAutoOpened = false
        _state.update { it.copy(monitorKeyboardOpen = open) }
    }

    fun setMonitorTouchClickEnabled(enabled: Boolean) {
        _state.update { it.copy(monitorTouchClickEnabled = enabled) }
    }

    private fun detectPhoneDisplaySpec(): PhoneDisplaySpec {
        val app = getApplication<Application>()
        val dm = app.getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager
        val display = dm?.getDisplay(Display.DEFAULT_DISPLAY)
        val mode = display?.mode
        if (mode != null && mode.physicalWidth > 0 && mode.physicalHeight > 0) {
            val w = mode.physicalWidth
            val h = mode.physicalHeight
            return PhoneDisplaySpec(
                maxEdge = maxOf(w, h),
                minEdge = minOf(w, h),
                refreshFps = mode.refreshRate.toInt().coerceIn(30, 120),
            )
        }
        val metrics = app.resources.displayMetrics
        return PhoneDisplaySpec(
            maxEdge = maxOf(metrics.widthPixels, metrics.heightPixels),
            minEdge = minOf(metrics.widthPixels, metrics.heightPixels),
            refreshFps = 60,
        )
    }

    fun disconnectPcSession() {
        if (_state.value.monitorActive) {
            disconnectMonitor()
        }
        if (_state.value.micActive) {
            micStreamer.stop()
            micJob?.cancel()
            micJob = null
        }
        if (_state.value.speakerActive) {
            speakerReceiver.stop()
            speakerJob?.cancel()
            speakerJob = null
        }
        if (_state.value.webcamActive) {
            stopWebcamInternal(clearStatus = true)
        }
        stopClipboardSyncInternal()
        if (_state.value.mirrorOnPcActive) {
            togglePhoneMirrorOnPc()
        }
        _state.update {
            it.copy(
                sessionDisconnected = true,
                micActive = false,
                micLevel = 0f,
                speakerActive = false,
                webcamActive = false,
                webcamFps = 0,
                webcamStatusText = null,
                webcamErrorText = null,
                clipboardSyncConnected = false,
                audioStatusText = null,
                monitorErrorText = null,
                feedback = null,
            )
        }
    }

    fun reconnectPcSession() {
        _state.update { it.copy(sessionDisconnected = false, feedback = null, monitorErrorText = null) }
        val addr = _state.value.settings.pcAddress.ifBlank {
            _state.value.discoveredPcs.firstOrNull()?.baseUrl.orEmpty()
        }
        if (addr.isNotBlank()) {
            loadPcWallpaperIfNeeded(addr, force = true)
        }
        scanLocalNetwork(silent = true)
        reconcileClipboardSyncConnection()
    }

    fun connectMonitor() {
        _state.update { it.copy(sessionDisconnected = false) }
        val current = _state.value
        val targetHost = if (current.settings.monitorTransport == MonitorTransport.USB) {
            "127.0.0.1"
        } else {
            current.monitorHostInput.trim()
                .ifBlank { LanSubnetScanner.extractHostFromAddress(current.settings.pcAddress) }
                .ifBlank { current.discoveredPcs.firstOrNull()?.address.orEmpty() }
        }
        if (targetHost.isBlank()) {
            _state.update {
                it.copy(
                    monitorErrorText = "No se detectó la IP del PC. Buscando en tu red local…",
                    monitorStatusText = "Desconectado",
                )
            }
            scanLocalNetwork(silent = false)
            return
        }

        val displaySpec = detectPhoneDisplaySpec()
        monitorJob?.cancel()
        focusWatchJob?.cancel()
        _state.update {
            it.copy(
                monitorActive = true,
                monitorErrorText = null,
                monitorHostInput = if (it.settings.monitorTransport == MonitorTransport.WIFI) targetHost else it.monitorHostInput,
            )
        }

        if (current.settings.autoKeyboardOnTextTap) {
            startFocusWatcher(targetHost)
        } else {
            keyboardAutoOpened = false
        }

        monitorJob = viewModelScope.launch {
            var attempts = 0
            while (isActive && _state.value.monitorActive) {
                val statusLabel = if (attempts == 0) {
                    "Conectando con $targetHost:$SCREEN_STREAM_PORT…"
                } else {
                    "Reconectando con $targetHost:$SCREEN_STREAM_PORT…"
                }
                _state.update { it.copy(monitorStatusText = statusLabel) }

                var receivedHeader = false
                var lastErr: String? = null
                monitorClient.receive(
                    host = targetHost,
                    port = SCREEN_STREAM_PORT,
                    displaySpec = displaySpec,
                    decoder = monitorDecoder,
                    onHeader = { header ->
                        receivedHeader = true
                        attempts = 0
                        _state.update {
                            it.copy(
                                monitorStatusText = "En vivo · ${header.width}×${header.height} ($targetHost)",
                                monitorErrorText = null,
                                monitorVideoWidth = header.width,
                                monitorVideoHeight = header.height,
                            )
                        }
                    },
                    onError = { err ->
                        lastErr = err
                    },
                )

                if (!isActive || !_state.value.monitorActive) break
                attempts += 1
                if (!receivedHeader && attempts >= 2 && _state.value.settings.monitorTransport == MonitorTransport.USB) {
                    val wifiHost = resolveWifiHost()
                    if (wifiHost.isNotBlank()) {
                        switchUsbToWifiFallback(reconnectMonitorNow = true)
                        return@launch
                    }
                }
                if (!receivedHeader && attempts >= 3) {
                    _state.update {
                        it.copy(
                            monitorActive = false,
                            monitorExpanded = false,
                            monitorKeyboardOpen = false,
                            monitorStatusText = "Desconectado",
                            monitorErrorText = ConnectionErrorFormatter.formatMessage(
                                lastErr,
                                "No se pudo conectar con el monitor del PC.",
                            ),
                        )
                    }
                    monitorDecoder.release()
                    break
                }
                delay(800L)
            }
        }
    }

    fun disconnectMonitor() {
        monitorJob?.cancel()
        monitorJob = null
        focusWatchJob?.cancel()
        focusWatchJob = null
        keyboardAutoOpened = false
        monitorDecoder.release()
        _state.update {
            it.copy(
                monitorActive = false,
                monitorExpanded = false,
                monitorKeyboardOpen = false,
                monitorStatusText = "Desconectado",
                monitorErrorText = null,
            )
        }
    }

    fun sendRemoteText(text: String) {
        if (!_state.value.monitorActive || text.isEmpty()) return
        monitorClient.enqueueInputFrame(StreamInputProtocol.encodeTextFrame(text))
    }

    fun sendRemoteKey(vk: Int, modifiers: Int = 0) {
        if (!_state.value.monitorActive) return
        monitorClient.enqueueInputFrame(StreamInputProtocol.encodeKeyFrame(vk, modifiers))
    }

    fun sendRemoteTap(xFraction: Float, yFraction: Float, rightClick: Boolean = false) {
        if (!_state.value.monitorActive) return
        val xNorm = (xFraction.coerceIn(0f, 1f) * 65535f).toInt()
        val yNorm = (yFraction.coerceIn(0f, 1f) * 65535f).toInt()
        val button = if (rightClick) 2 else 1
        monitorClient.enqueueInputFrame(StreamInputProtocol.encodeMouseClickFrame(button, xNorm, yNorm))
    }

    fun sendRemoteTouch(contacts: List<TouchContact>) {
        if (!_state.value.monitorActive || contacts.isEmpty()) return
        monitorClient.enqueueInputFrame(StreamInputProtocol.encodeTouchFrame(contacts))
    }

    private fun resolveTargetHost(): String {
        val current = _state.value
        return if (current.settings.monitorTransport == MonitorTransport.USB) {
            "127.0.0.1"
        } else {
            current.monitorHostInput.trim()
                .ifBlank { LanSubnetScanner.extractHostFromAddress(current.settings.pcAddress) }
                .ifBlank { current.discoveredPcs.firstOrNull()?.address.orEmpty() }
        }
    }

    fun togglePhoneMic() {
        _state.update { it.copy(sessionDisconnected = false) }
        if (_state.value.micActive) {
            micStreamer.stop()
            micJob?.cancel()
            micJob = null
            _state.update { it.copy(micActive = false, micLevel = 0f, audioStatusText = "Micrófono detenido") }
            return
        }
        val targetHost = resolveTargetHost()
        if (targetHost.isBlank()) {
            _state.update { it.copy(audioStatusText = "No se detectó la IP del PC para enviar el micrófono.") }
            return
        }
        micStreamer.stop()
        micJob?.cancel()
        _state.update { it.copy(micActive = true, audioStatusText = "Conectando micrófono → $targetHost…") }
        micJob = viewModelScope.launch {
            micStreamer.stream(
                host = targetHost,
                onConnected = { targetName ->
                    val suffix = if (targetName.isNotBlank()) " → $targetName" else " → PC"
                    _state.update { it.copy(audioStatusText = "Micrófono en vivo$suffix (48 kHz)") }
                },
                onLevel = { lvl ->
                    _state.update { it.copy(micLevel = lvl) }
                },
                onError = { err ->
                    _state.update { it.copy(micActive = false, micLevel = 0f, audioStatusText = err) }
                },
            )
            _state.update { if (it.micActive) it.copy(micActive = false, micLevel = 0f) else it }
        }
    }

    fun togglePcSpeaker() {
        _state.update { it.copy(sessionDisconnected = false) }
        if (_state.value.speakerActive) {
            speakerReceiver.stop()
            speakerJob?.cancel()
            speakerJob = null
            _state.update { it.copy(speakerActive = false, audioStatusText = "Parlante detenido") }
            return
        }
        val targetHost = resolveTargetHost()
        if (targetHost.isBlank()) {
            _state.update { it.copy(audioStatusText = "No se detectó la IP del PC para el audio.") }
            return
        }
        speakerReceiver.stop()
        speakerJob?.cancel()
        _state.update { it.copy(speakerActive = true, audioStatusText = "Conectando audio PC → parlante…") }
        speakerJob = viewModelScope.launch {
            speakerReceiver.play(
                host = targetHost,
                onConnected = {
                    _state.update { it.copy(audioStatusText = "Parlante en vivo ← PC (48 kHz)") }
                },
                onError = { err ->
                    _state.update { it.copy(speakerActive = false, audioStatusText = err) }
                },
            )
            _state.update { if (it.speakerActive) it.copy(speakerActive = false) else it }
        }
    }

    // ── Portapapeles universal bidireccional (`SYNC` en TCP 49297) ──

    fun onAppWindowFocusGained() {
        syncLocalClipboardToPc(retryDelaysMs = listOf(0L, 250L, 800L))
    }

    fun onScreenCaptured() {
        // Las capturas de pantalla en Android 13+ tardan unos milisegundos en escribirse al portapapeles.
        syncLocalClipboardToPc(retryDelaysMs = listOf(350L, 900L, 1800L))
    }

    fun onIncomingSharedImage(uri: Uri) {
        val current = _state.value
        if (!current.settings.clipboardSyncEnabled || current.sessionDisconnected) {
            setFeedback("Activa el portapapeles universal para enviar capturas al PC.", true)
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            val packet = clipboardSyncClient.encodeImageUriToPacket(getApplication(), uri)
            if (packet == null) {
                setFeedback("No se pudo leer la imagen compartida.", true)
                return@launch
            }
            if (clipboardSyncClient.enqueueLocal(packet)) {
                val label = "Captura enviada al PC (${packet.payload.size / 1024} KB)"
                _state.update {
                    it.copy(
                        clipboardLastActivity = label,
                        feedback = label,
                        feedbackIsError = false,
                    )
                }
            } else {
                setFeedback("Conecta primero con tu PC para copiar la imagen al portapapeles.", true)
            }
        }
    }

    fun setClipboardSyncEnabled(enabled: Boolean) {
        viewModelScope.launch { prefsStore.setClipboardSyncEnabled(enabled) }
        if (!enabled) {
            stopClipboardSyncInternal()
            _state.update {
                it.copy(
                    clipboardSyncConnected = false,
                    clipboardLastActivity = "Sincronización pausada",
                )
            }
        } else {
            _state.update { it.copy(sessionDisconnected = false) }
            reconcileClipboardSyncConnection(forceRestart = true)
        }
    }

    private fun stopClipboardSyncInternal() {
        clipboardSyncClient.stop()
        clipboardJob?.cancel()
        clipboardJob = null
        clipboardSyncHost = null
    }

    private fun reconcileClipboardSyncConnection(forceRestart: Boolean = false) {
        val current = _state.value
        if (current.sessionDisconnected) {
            stopClipboardSyncInternal()
            if (current.clipboardSyncConnected) {
                _state.update { it.copy(clipboardSyncConnected = false) }
            }
            return
        }
        val targetHost = resolveTargetHost()
        if (targetHost.isBlank()) {
            stopClipboardSyncInternal()
            return
        }
        if (!forceRestart && clipboardJob?.isActive == true && clipboardSyncHost == targetHost) {
            return
        }
        stopClipboardSyncInternal()
        clipboardSyncHost = targetHost
        clipboardJob = viewModelScope.launch {
            while (isActive && !_state.value.sessionDisconnected) {
                val hostNow = resolveTargetHost().ifBlank { targetHost }
                clipboardSyncClient.runSession(
                    host = hostNow,
                    onConnected = {
                        _state.update { it.copy(clipboardSyncConnected = true) }
                        if (_state.value.settings.clipboardSyncEnabled) {
                            syncLocalClipboardToPc()
                        }
                    },
                    onRemotePacket = { packet ->
                        viewModelScope.launch(Dispatchers.Main) {
                            if (!_state.value.settings.clipboardSyncEnabled) return@launch
                            val summary = clipboardSyncClient.applyRemotePacketToClipboard(
                                getApplication(),
                                packet,
                            )
                            if (summary != null) {
                                _state.update { it.copy(clipboardLastActivity = summary) }
                            }
                        }
                    },
                    onRemoteCommand = { cmd ->
                        viewModelScope.launch(Dispatchers.Main) {
                            handleRemoteCommandFromPc(cmd)
                        }
                    },
                    onDisconnected = {
                        _state.update { it.copy(clipboardSyncConnected = false) }
                    },
                )
                if (!isActive || _state.value.sessionDisconnected) {
                    break
                }
                delay(3_000L)
            }
        }
    }

    fun handleRemoteCommandFromPc(command: String) {
        val app = getApplication<Application>()
        when (command.trim().lowercase()) {
            "webcam:start" -> {
                if (_state.value.webcamActive) return
                val granted = ContextCompat.checkSelfPermission(app, Manifest.permission.CAMERA) ==
                    PackageManager.PERMISSION_GRANTED
                if (granted) {
                    startWebcamStream()
                } else {
                    _state.update {
                        it.copy(
                            webcamErrorText = "Concede el permiso de cámara tocando «Cámara web» en el teléfono.",
                        )
                    }
                }
            }
            "webcam:front", "webcam:back", "webcam:switch" -> {
                val targetFront = when (command.trim().lowercase()) {
                    "webcam:front" -> true
                    "webcam:back" -> false
                    else -> !_state.value.settings.webcamFrontFacing
                }
                val alreadyActiveSame = _state.value.webcamActive &&
                    _state.value.settings.webcamFrontFacing == targetFront
                if (alreadyActiveSame) return

                viewModelScope.launch { prefsStore.setWebcamFrontFacing(targetFront) }
                _state.update {
                    it.copy(settings = it.settings.copy(webcamFrontFacing = targetFront))
                }
                val granted = ContextCompat.checkSelfPermission(app, Manifest.permission.CAMERA) ==
                    PackageManager.PERMISSION_GRANTED
                if (granted) {
                    startWebcamStream()
                } else {
                    _state.update {
                        it.copy(
                            webcamErrorText = "Concede el permiso de cámara tocando «Cámara web» en el teléfono.",
                        )
                    }
                }
            }
            "webcam:stop" -> {
                if (_state.value.webcamActive) {
                    stopWebcamInternal(clearStatus = false)
                    _state.update {
                        it.copy(
                            webcamActive = false,
                            webcamFps = 0,
                            webcamStatusText = "Cámara web detenida desde el PC",
                            webcamErrorText = null,
                        )
                    }
                }
            }
            "mic:start" -> {
                if (_state.value.micActive) return
                val granted = ContextCompat.checkSelfPermission(app, Manifest.permission.RECORD_AUDIO) ==
                    PackageManager.PERMISSION_GRANTED
                if (granted) {
                    togglePhoneMic()
                } else {
                    _state.update {
                        it.copy(
                            audioStatusText = "Concede el permiso de micrófono tocando «Micrófono» en el teléfono.",
                        )
                    }
                }
            }
            "mic:stop" -> {
                if (_state.value.micActive) {
                    togglePhoneMic()
                }
            }
            "speaker:toggle" -> togglePcSpeaker()
            "speaker:start" -> if (!_state.value.speakerActive) togglePcSpeaker()
            "speaker:stop" -> if (_state.value.speakerActive) togglePcSpeaker()
        }
    }

    private fun syncLocalClipboardToPc(retryDelaysMs: List<Long> = listOf(0L)) {
        val current = _state.value
        if (!current.settings.clipboardSyncEnabled || !current.clipboardSyncConnected || current.sessionDisconnected) {
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            var elapsed = 0L
            for (targetDelay in retryDelaysMs) {
                val waitMs = (targetDelay - elapsed).coerceAtLeast(0L)
                if (waitMs > 0L) {
                    delay(waitMs)
                    elapsed = targetDelay
                }
                val latest = _state.value
                if (!latest.settings.clipboardSyncEnabled || !latest.clipboardSyncConnected || latest.sessionDisconnected) {
                    return@launch
                }
                val packet = clipboardSyncClient.captureLocalClipboard(getApplication()) ?: continue
                if (clipboardSyncClient.enqueueLocal(packet)) {
                    val label = when (packet.kind) {
                        com.biglexj.synapse.monitor.ClipboardSyncProtocol.KIND_IMAGE ->
                            "Imagen enviada al PC (${packet.payload.size / 1024} KB)"
                        else -> {
                            val preview = String(packet.payload, Charsets.UTF_8)
                                .trim()
                                .replace('\n', ' ')
                                .take(40)
                            "Texto enviado al PC: «$preview»"
                        }
                    }
                    _state.update { it.copy(clipboardLastActivity = label) }
                }
                return@launch
            }
        }
    }

    // ── Cámara del teléfono como cámara web del PC (`SYNV` en TCP 49297) ──

    fun attachWebcamPreviewSurface(surface: Surface?) {
        webcamStreamer.setPreviewSurface(surface)
    }

    fun toggleWebcam() {
        _state.update { it.copy(sessionDisconnected = false) }
        if (_state.value.webcamActive) {
            stopWebcamInternal(clearStatus = false)
            _state.update {
                it.copy(
                    webcamActive = false,
                    webcamFps = 0,
                    webcamStatusText = "Cámara web detenida",
                    webcamErrorText = null,
                )
            }
            return
        }
        startWebcamStream()
    }

    fun switchWebcamFacing() {
        val nextFront = !_state.value.settings.webcamFrontFacing
        viewModelScope.launch { prefsStore.setWebcamFrontFacing(nextFront) }
        _state.update { it.copy(settings = it.settings.copy(webcamFrontFacing = nextFront)) }
        if (_state.value.webcamActive) {
            startWebcamStream()
        }
    }

    fun setWebcamResolution(resolution: WebcamResolution) {
        viewModelScope.launch { prefsStore.setWebcamResolution(resolution) }
        _state.update { it.copy(settings = it.settings.copy(webcamResolution = resolution)) }
        if (_state.value.webcamActive) {
            startWebcamStream()
        }
    }

    private fun stopWebcamInternal(clearStatus: Boolean) {
        webcamStreamer.stop()
        webcamJob?.cancel()
        webcamJob = null
        if (clearStatus) {
            _state.update {
                it.copy(
                    webcamActive = false,
                    webcamFps = 0,
                    webcamStatusText = null,
                    webcamErrorText = null,
                )
            }
        }
    }

    private fun startWebcamStream() {
        val targetHost = resolveTargetHost()
        if (targetHost.isBlank()) {
            _state.update {
                it.copy(
                    webcamActive = false,
                    webcamErrorText = "No se detectó la IP del PC para activar la cámara web.",
                )
            }
            return
        }
        val settings = _state.value.settings
        val res = settings.webcamResolution
        val front = settings.webcamFrontFacing
        webcamStreamer.stop()
        webcamJob?.cancel()
        _state.update {
            it.copy(
                webcamActive = true,
                webcamFps = 0,
                webcamErrorText = null,
                webcamStatusText = "Conectando cámara web (${res.label}) → $targetHost…",
            )
        }
        webcamJob = viewModelScope.launch {
            webcamStreamer.stream(
                context = getApplication(),
                host = targetHost,
                frontFacing = front,
                targetWidth = res.width,
                targetHeight = res.height,
                targetFps = 30,
                onConnected = { w, h, isFront ->
                    val side = if (isFront) "Frontal" else "Trasera"
                    _state.update {
                        it.copy(
                            webcamStatusText = "Cámara web en vivo · $side ${w}×${h}",
                            webcamErrorText = null,
                            monitorErrorText = null,
                            webcamWidth = w,
                            webcamHeight = h,
                        )
                    }
                },
                onFpsUpdate = { fps ->
                    _state.update { it.copy(webcamFps = fps) }
                },
                onError = { err ->
                    _state.update {
                        it.copy(
                            webcamActive = false,
                            webcamFps = 0,
                            webcamErrorText = err,
                            webcamStatusText = null,
                        )
                    }
                },
            )
            _state.update { if (it.webcamActive) it.copy(webcamActive = false, webcamFps = 0) else it }
        }
    }

    // ── Despacho y preferencias ──

    fun onInputChange(value: String) {
        _state.update {
            it.copy(
                inputText = value,
                classification = EcosystemCatalog.classifyIntent(value),
            )
        }
    }

    fun onIncomingShare(text: String) {
        val cleaned = text.trim()
        if (cleaned.isEmpty()) return
        _state.update {
            it.copy(
                inputText = cleaned,
                classification = EcosystemCatalog.classifyIntent(cleaned),
                feedback = "Enlace o texto recibido desde Compartir.",
                feedbackIsError = false,
            )
        }
    }

    fun selectTarget(target: DispatchTarget) {
        _state.update { it.copy(target = target) }
    }

    fun clearFeedback() {
        _state.update { it.copy(feedback = null, feedbackIsError = false) }
    }

    fun setThemeFamily(family: ThemeFamily) {
        viewModelScope.launch { prefsStore.setThemeFamily(family) }
    }

    fun setThemeMode(mode: ThemeMode) {
        viewModelScope.launch { prefsStore.setThemeMode(mode) }
    }

    fun setMonitorTransport(transport: MonitorTransport) {
        if (_state.value.monitorActive) {
            disconnectMonitor()
        }
        viewModelScope.launch { prefsStore.setMonitorTransport(transport) }
    }

    fun setAutoKeyboardOnTextTap(enabled: Boolean) {
        viewModelScope.launch { prefsStore.setAutoKeyboardOnTextTap(enabled) }
        val current = _state.value
        if (!enabled) {
            focusWatchJob?.cancel()
            focusWatchJob = null
            if (keyboardAutoOpened) {
                keyboardAutoOpened = false
                _state.update { it.copy(monitorKeyboardOpen = false) }
            }
        } else if (current.monitorActive) {
            val targetHost = if (current.settings.monitorTransport == MonitorTransport.USB) {
                "127.0.0.1"
            } else {
                current.monitorHostInput.trim()
                    .ifBlank { LanSubnetScanner.extractHostFromAddress(current.settings.pcAddress) }
                    .ifBlank { current.discoveredPcs.firstOrNull()?.address.orEmpty() }
            }
            if (targetHost.isNotBlank()) {
                startFocusWatcher(targetHost)
            }
        }
    }

    private fun startFocusWatcher(targetHost: String) {
        focusWatchJob?.cancel()
        focusWatchJob = viewModelScope.launch {
            textFocusWatcher.watch(host = targetHost) { focused ->
                if (!_state.value.monitorActive || !_state.value.settings.autoKeyboardOnTextTap) {
                    return@watch
                }
                if (focused) {
                    if (!_state.value.monitorKeyboardOpen) {
                        keyboardAutoOpened = true
                        _state.update { it.copy(monitorKeyboardOpen = true) }
                    }
                } else if (keyboardAutoOpened) {
                    keyboardAutoOpened = false
                    _state.update { it.copy(monitorKeyboardOpen = false) }
                }
            }
        }
    }

    fun dispatchToApp(app: EcosystemApp, useInput: Boolean = true) {
        val current = _state.value
        val content = if (useInput) current.inputText.trim() else ""

        if (current.target == DispatchTarget.PHONE) {
            if (!app.supportsAndroid) {
                setFeedback("${app.name} solo está disponible en el PC.", true)
                return
            }
            AppLauncher.launchLocal(getApplication(), app, content)
                .onSuccess { msg -> setFeedback(msg, false) }
                .onFailure { err -> setFeedback(err.message ?: "No se pudo abrir ${app.name}.", true) }
            return
        }

        val token = credentialStore.loadToken()
        val address = current.settings.pcAddress.ifBlank {
            current.discoveredPcs.firstOrNull()?.baseUrl.orEmpty()
        }
        if (address.isBlank()) {
            setFeedback("No se detectó tu PC aún. Pulsa «Buscar PC» o abre Synapse en tu PC.", true)
            scanLocalNetwork(silent = false)
            return
        }
        if (token.isNullOrBlank()) {
            setFeedback("PC detectado en $address. Escanea el QR de Synapse en tu PC una vez para autorizar.", true)
            return
        }

        viewModelScope.launch {
            _state.update { it.copy(busy = true, feedback = null) }
            val result = withContext(Dispatchers.IO) {
                lanClient.dispatch(address, token, app.id, content)
            }
            _state.update { it.copy(busy = false) }
            result
                .onSuccess { res ->
                    if (res.success) {
                        onInputChange("")
                        setFeedback(res.message, false)
                    } else {
                        setFeedback(res.message, true)
                    }
                }
                .onFailure { err ->
                    setFeedback(
                        ConnectionErrorFormatter.format(err, "No se pudo conectar con el PC."),
                        true,
                    )
                }
        }
    }

    fun handlePairingQr(rawQr: String) {
        val payload = SynapseLanParser.parsePairingQr(rawQr).getOrElse { err ->
            setFeedback(err.message ?: "QR inválido.", true)
            return
        }
        val deviceName = "${Build.MANUFACTURER} ${Build.MODEL}".trim().ifBlank { "Android" }
        viewModelScope.launch {
            _state.update { it.copy(busy = true, feedback = null) }
            val fallbackLanUrl = _state.value.discoveredPcs.firstOrNull()?.baseUrl
            val claimAttempt = withContext(Dispatchers.IO) {
                val primary = lanClient.claimPairing(payload, deviceName)
                if (primary.isSuccess || fallbackLanUrl.isNullOrBlank() || fallbackLanUrl == payload.address) {
                    primary.map { it to payload.address }
                } else {
                    lanClient.claimPairing(payload.copy(address = fallbackLanUrl), deviceName)
                        .map { it to fallbackLanUrl }
                }
            }
            _state.update { it.copy(busy = false) }
            claimAttempt
                .onSuccess { (claim, resolvedAddress) ->
                    credentialStore.saveToken(claim.token)
                    prefsStore.setPcInfo(resolvedAddress, claim.pcName)
                    val host = LanSubnetScanner.extractHostFromAddress(resolvedAddress)
                    _state.update {
                        it.copy(
                            isPaired = true,
                            monitorHostInput = host.ifBlank { it.monitorHostInput },
                            pcStatusText = "Conectado con ${claim.pcName} ($host)",
                        )
                    }
                    setFeedback("Vinculado correctamente con ${claim.pcName}.", false)
                }
                .onFailure { err ->
                    setFeedback(
                        ConnectionErrorFormatter.format(err, "No se pudo completar la vinculación QR."),
                        true,
                    )
                }
        }
    }

    fun pairWithCode(rawCode: String, explicitAddress: String = "") {
        val cleanCode = rawCode.filter { it.isDigit() }
        if (cleanCode.length != 6) {
            setFeedback("Ingresa el código de 6 dígitos generado en tu PC.", true)
            return
        }
        val address = explicitAddress.trim()
            .ifBlank { _state.value.settings.pcAddress.trim() }
            .ifBlank { _state.value.discoveredPcs.firstOrNull()?.baseUrl.orEmpty() }
        if (address.isBlank()) {
            setFeedback("No se detectó tu PC en red local. Pulsa «Buscar en red» o ingresa su IP.", true)
            return
        }
        val deviceName = "${Build.MANUFACTURER} ${Build.MODEL}".trim().ifBlank { "Android" }
        viewModelScope.launch {
            _state.update { it.copy(busy = true, feedback = null) }
            val result = withContext(Dispatchers.IO) {
                lanClient.claimPairingCode(address, cleanCode, deviceName)
            }
            _state.update { it.copy(busy = false) }
            result
                .onSuccess { claim ->
                    val normalized = SynapseLanParser.normalizeBaseUrl(address).getOrDefault(address)
                    credentialStore.saveToken(claim.token)
                    prefsStore.setPcInfo(normalized, claim.pcName)
                    val host = LanSubnetScanner.extractHostFromAddress(normalized)
                    _state.update {
                        it.copy(
                            isPaired = true,
                            monitorHostInput = host.ifBlank { it.monitorHostInput },
                            pcStatusText = "Conectado con ${claim.pcName} ($host)",
                        )
                    }
                    setFeedback("Vinculado de forma permanente con ${claim.pcName}.", false)
                }
                .onFailure { err ->
                    setFeedback(
                        ConnectionErrorFormatter.format(err, "No se pudo vincular con ese código."),
                        true,
                    )
                }
        }
    }

    fun checkPcConnection(rawAddress: String) {
        val address = rawAddress.trim().ifBlank { _state.value.settings.pcAddress }
        if (address.isBlank()) {
            scanLocalNetwork(silent = false)
            return
        }
        viewModelScope.launch {
            _state.update { it.copy(busy = true, feedback = null) }
            val token = credentialStore.loadToken()
            val normalized = SynapseLanParser.normalizeBaseUrl(address).getOrElse { err ->
                _state.update { it.copy(busy = false) }
                setFeedback(err.message ?: "Dirección inválida.", true)
                return@launch
            }
            val host = LanSubnetScanner.extractHostFromAddress(normalized)
            val result = withContext(Dispatchers.IO) {
                if (!token.isNullOrBlank()) {
                    lanClient.pairedStatus(normalized, token).map { st ->
                        if (st.linked) {
                            true to "Conectado con ${st.pcName} ($host)"
                        } else {
                            false to "PC detectado ($host) · Falta vincular QR"
                        }
                    }
                } else {
                    lanClient.checkStatus(normalized).map { st ->
                        false to "PC detectado ($host · $st)"
                    }
                }
            }
            _state.update { it.copy(busy = false) }
            result
                .onSuccess { (linked, status) ->
                    prefsStore.setPcInfo(normalized, _state.value.settings.pcName)
                    loadPcWallpaperIfNeeded(normalized)
                    _state.update {
                        it.copy(
                            isPaired = linked,
                            monitorHostInput = host.ifBlank { it.monitorHostInput },
                            pcStatusText = status,
                        )
                    }
                    setFeedback("PC Synapse accesible: $status", false)
                }
                .onFailure { err ->
                    _state.update { it.copy(pcStatusText = "Sin conexión") }
                    setFeedback(
                        ConnectionErrorFormatter.format(err, "No se recibió respuesta del PC."),
                        true,
                    )
                }
        }
    }

    fun togglePhoneMirrorOnPc() {
        _state.update { it.copy(sessionDisconnected = false) }
        val current = _state.value
        if (current.mirrorBusy) return
        val token = credentialStore.loadToken()
        val address = current.settings.pcAddress.ifBlank {
            current.discoveredPcs.firstOrNull()?.baseUrl.orEmpty()
        }
        if (address.isBlank()) {
            setFeedback("Conecta primero con tu PC desde Ajustes → Conexiones.", true)
            return
        }
        if (token.isNullOrBlank()) {
            setFeedback("Escanea el QR de Synapse en tu PC (Ajustes → Conexiones) para autorizar.", true)
            return
        }
        val action = if (current.mirrorOnPcActive) "stop" else "start"
        viewModelScope.launch {
            _state.update { it.copy(mirrorBusy = true, feedback = null) }
            val result = withContext(Dispatchers.IO) {
                lanClient.toggleMirrorOnPc(address, token, action)
            }
            _state.update { it.copy(mirrorBusy = false) }
            result
                .onSuccess { res ->
                    _state.update { it.copy(mirrorOnPcActive = res.active) }
                    setFeedback(res.message, !res.success)
                }
                .onFailure { err ->
                    setFeedback(
                        ConnectionErrorFormatter.format(err, "No se pudo clonar el teléfono en el PC."),
                        true,
                    )
                }
        }
    }

    fun revokePairing() {
        credentialStore.clearToken()
        viewModelScope.launch {
            prefsStore.clearPcInfo()
            _state.update {
                it.copy(
                    isPaired = false,
                    pcStatusText = "Sin vincular",
                    feedback = "Vinculación revocada en este teléfono.",
                    feedbackIsError = false,
                )
            }
        }
    }

    fun setFeedback(message: String, isError: Boolean) {
        _state.update { it.copy(feedback = message, feedbackIsError = isError) }
    }

    private fun resolveWifiHost(): String {
        val current = _state.value
        return current.monitorHostInput.trim()
            .ifBlank { LanSubnetScanner.extractHostFromAddress(current.settings.pcAddress) }
            .ifBlank { current.discoveredPcs.firstOrNull()?.address.orEmpty() }
    }

    private fun isUsbPhysicallyConnected(): Boolean {
        val app = getApplication<Application>()
        val usbIntent = runCatching {
            ContextCompat.registerReceiver(
                app,
                null,
                IntentFilter("android.hardware.usb.action.USB_STATE"),
                ContextCompat.RECEIVER_EXPORTED,
            )
        }.getOrNull()
        if (usbIntent != null && usbIntent.hasExtra("connected")) {
            return usbIntent.getBooleanExtra("connected", false)
        }
        val battery = runCatching {
            app.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        }.getOrNull()
        val plugged = battery?.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) ?: 0
        return (plugged and BatteryManager.BATTERY_PLUGGED_USB) != 0
    }

    private fun registerUsbDisconnectWatcher() {
        val app = getApplication<Application>()
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_POWER_DISCONNECTED)
            addAction("android.hardware.usb.action.USB_STATE")
        }
        runCatching {
            ContextCompat.registerReceiver(
                app,
                usbDisconnectReceiver,
                filter,
                ContextCompat.RECEIVER_EXPORTED,
            )
            usbReceiverRegistered = true
        }
    }

    private fun switchUsbToWifiFallback(reconnectMonitorNow: Boolean = false) {
        val wasMonitorActive = _state.value.monitorActive || reconnectMonitorNow
        val wasWebcamActive = _state.value.webcamActive
        viewModelScope.launch { prefsStore.setMonitorTransport(MonitorTransport.WIFI) }
        _state.update { current ->
            current.copy(
                settings = current.settings.copy(monitorTransport = MonitorTransport.WIFI),
                monitorErrorText = null,
                webcamErrorText = null,
                feedback = "Cable USB desconectado · Cambiado automáticamente a Wi-Fi.",
                feedbackIsError = false,
            )
        }
        reconcileClipboardSyncConnection(forceRestart = true)
        if (wasMonitorActive) {
            connectMonitor()
        }
        if (wasWebcamActive) {
            startWebcamStream()
        }
    }

    override fun onCleared() {
        runCatching { clipboardManager?.removePrimaryClipChangedListener(clipboardListener) }
        if (usbReceiverRegistered) {
            runCatching { getApplication<Application>().unregisterReceiver(usbDisconnectReceiver) }
            usbReceiverRegistered = false
        }
        stopClipboardSyncInternal()
        stopWebcamInternal(clearStatus = false)
        monitorJob?.cancel()
        focusWatchJob?.cancel()
        micStreamer.stop()
        micJob?.cancel()
        speakerReceiver.stop()
        speakerJob?.cancel()
        monitorDecoder.release()
        super.onCleared()
    }
}
