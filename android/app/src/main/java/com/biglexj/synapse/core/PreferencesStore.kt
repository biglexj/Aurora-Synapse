package com.biglexj.synapse.core

import android.content.Context
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

enum class ThemeFamily(val id: String, val label: String) {
    DYNAMIC("dynamic", "Dinámico"),
    AURORA("aurora", "Aurora");

    companion object {
        fun fromId(raw: String?): ThemeFamily = when (raw) {
            "dynamic", "classic" -> DYNAMIC
            else -> AURORA
        }
    }
}

enum class ThemeMode(val id: String, val label: String) {
    SYSTEM("system", "Sistema"),
    LIGHT("light", "Claro"),
    DARK("dark", "Oscuro");

    companion object {
        fun fromId(raw: String?): ThemeMode =
            entries.firstOrNull { it.id == raw } ?: SYSTEM
    }
}

enum class MonitorTransport(val id: String, val label: String) {
    WIFI("wifi", "Wi-Fi"),
    USB("usb", "USB (adb reverse)");

    companion object {
        fun fromId(raw: String?): MonitorTransport =
            entries.firstOrNull { it.id == raw } ?: WIFI
    }
}

enum class WebcamResolution(val id: String, val label: String, val width: Int, val height: Int) {
    HD_720("720p", "720p", 1280, 720),
    FHD_1080("1080p", "1080p", 1920, 1080),
    UHD_4K("4k", "4K", 3840, 2160);

    companion object {
        fun fromId(raw: String?): WebcamResolution =
            entries.firstOrNull { it.id == raw } ?: FHD_1080
    }
}

data class UserSettings(
    val themeFamily: ThemeFamily = ThemeFamily.AURORA,
    val themeMode: ThemeMode = ThemeMode.SYSTEM,
    val pcAddress: String = "",
    val pcName: String = "",
    val monitorTransport: MonitorTransport = MonitorTransport.WIFI,
    val autoKeyboardOnTextTap: Boolean = false,
    val clipboardSyncEnabled: Boolean = true,
    val webcamResolution: WebcamResolution = WebcamResolution.HD_720,
    val webcamFrontFacing: Boolean = false,
)

private val Context.synapseDataStore by preferencesDataStore(name = "synapse_settings")

class PreferencesStore(private val context: Context) {
    private object Keys {
        val THEME_FAMILY = stringPreferencesKey("theme_family")
        val THEME_MODE = stringPreferencesKey("theme_mode")
        val PC_ADDRESS = stringPreferencesKey("pc_address")
        val PC_NAME = stringPreferencesKey("pc_name")
        val MONITOR_TRANSPORT = stringPreferencesKey("monitor_transport")
        val AUTO_KEYBOARD_ON_TEXT_TAP = booleanPreferencesKey("auto_keyboard_on_text_tap")
        val CLIPBOARD_SYNC_ENABLED = booleanPreferencesKey("clipboard_sync_enabled")
        val WEBCAM_RESOLUTION = stringPreferencesKey("webcam_resolution")
        val WEBCAM_FRONT_FACING = booleanPreferencesKey("webcam_front_facing")
    }

    val settingsFlow: Flow<UserSettings> = context.synapseDataStore.data.map { prefs ->
        UserSettings(
            themeFamily = ThemeFamily.fromId(prefs[Keys.THEME_FAMILY]),
            themeMode = ThemeMode.fromId(prefs[Keys.THEME_MODE]),
            pcAddress = prefs[Keys.PC_ADDRESS].orEmpty(),
            pcName = prefs[Keys.PC_NAME].orEmpty(),
            monitorTransport = MonitorTransport.fromId(prefs[Keys.MONITOR_TRANSPORT]),
            autoKeyboardOnTextTap = prefs[Keys.AUTO_KEYBOARD_ON_TEXT_TAP] ?: false,
            clipboardSyncEnabled = prefs[Keys.CLIPBOARD_SYNC_ENABLED] ?: true,
            webcamResolution = WebcamResolution.fromId(prefs[Keys.WEBCAM_RESOLUTION]),
            webcamFrontFacing = prefs[Keys.WEBCAM_FRONT_FACING] ?: false,
        )
    }

    suspend fun setThemeFamily(value: ThemeFamily) {
        context.synapseDataStore.edit { it[Keys.THEME_FAMILY] = value.id }
    }

    suspend fun setThemeMode(value: ThemeMode) {
        context.synapseDataStore.edit { it[Keys.THEME_MODE] = value.id }
    }

    suspend fun setPcInfo(address: String, name: String) {
        context.synapseDataStore.edit {
            it[Keys.PC_ADDRESS] = address
            it[Keys.PC_NAME] = name
        }
    }

    suspend fun clearPcInfo() {
        context.synapseDataStore.edit {
            it.remove(Keys.PC_ADDRESS)
            it.remove(Keys.PC_NAME)
        }
    }

    suspend fun setMonitorTransport(value: MonitorTransport) {
        context.synapseDataStore.edit { it[Keys.MONITOR_TRANSPORT] = value.id }
    }

    suspend fun setAutoKeyboardOnTextTap(value: Boolean) {
        context.synapseDataStore.edit { it[Keys.AUTO_KEYBOARD_ON_TEXT_TAP] = value }
    }

    suspend fun setClipboardSyncEnabled(value: Boolean) {
        context.synapseDataStore.edit { it[Keys.CLIPBOARD_SYNC_ENABLED] = value }
    }

    suspend fun setWebcamResolution(value: WebcamResolution) {
        context.synapseDataStore.edit { it[Keys.WEBCAM_RESOLUTION] = value.id }
    }

    suspend fun setWebcamFrontFacing(value: Boolean) {
        context.synapseDataStore.edit { it[Keys.WEBCAM_FRONT_FACING] = value }
    }
}
