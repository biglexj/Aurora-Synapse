package com.biglexj.synapse.core

import android.content.Context
import android.net.wifi.WifiManager
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.SocketTimeoutException

data class DiscoveredPc(
    val deviceId: String,
    val deviceName: String,
    val address: String,
    val port: Int,
    val targetApp: String,
    val capabilities: List<String>,
) {
    val baseUrl: String get() = "http://$address:$port"
}

object UdpBeaconParser {
    const val BEACON_PORT = 49289

    private fun extractString(raw: String, key: String): String {
        val pattern = Regex("\"${Regex.escape(key)}\"\\s*:\\s*\"((?:\\\\.|[^\"])*)\"")
        return pattern.find(raw)?.groupValues?.get(1)?.trim().orEmpty()
    }

    private fun extractInt(raw: String, key: String): Int {
        val pattern = Regex("\"${Regex.escape(key)}\"\\s*:\\s*(\\d+)")
        return pattern.find(raw)?.groupValues?.get(1)?.toIntOrNull() ?: 0
    }

    private fun extractStringArray(raw: String, key: String): List<String> {
        val arrPattern = Regex("\"${Regex.escape(key)}\"\\s*:\\s*\\[(.*?)]", setOf(RegexOption.DOT_MATCHES_ALL))
        val inner = arrPattern.find(raw)?.groupValues?.get(1) ?: return emptyList()
        return Regex("\"((?:\\\\.|[^\"])*)\"").findAll(inner)
            .map { it.groupValues[1].trim() }
            .filter { it.isNotEmpty() }
            .toList()
    }

    fun parseBeacon(rawJson: String, senderIp: String): DiscoveredPc? {
        if (!rawJson.trimStart().startsWith("{")) return null
        val port = extractInt(rawJson, "port")
        val deviceId = extractString(rawJson, "device_id")
        val deviceName = extractString(rawJson, "device_name")
        val targetApp = extractString(rawJson, "target_app")
        if (port <= 0 || port > 65535 || deviceId.isEmpty() || deviceName.isEmpty() || senderIp.isBlank()) {
            return null
        }
        val caps = extractStringArray(rawJson, "capabilities")
        return DiscoveredPc(
            deviceId = deviceId,
            deviceName = deviceName,
            address = senderIp,
            port = port,
            targetApp = targetApp,
            capabilities = caps,
        )
    }
}

class UdpBeaconListener(private val context: Context) {
    suspend fun listen(onDiscovered: (DiscoveredPc) -> Unit) = withContext(Dispatchers.IO) {
        val wifi = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        val lock = wifi?.createMulticastLock("synapse-beacon-lock")?.apply {
            setReferenceCounted(false)
            runCatching { acquire() }
        }
        var socket: DatagramSocket? = null
        try {
            socket = DatagramSocket(null).apply {
                reuseAddress = true
                soTimeout = 1200
                bind(InetSocketAddress(InetAddress.getByName("0.0.0.0"), UdpBeaconParser.BEACON_PORT))
            }
            val buffer = ByteArray(8192)
            while (currentCoroutineContext().isActive) {
                val packet = DatagramPacket(buffer, buffer.size)
                try {
                    socket.receive(packet)
                } catch (_: SocketTimeoutException) {
                    continue
                }
                val senderIp = packet.address?.hostAddress ?: continue
                val text = String(packet.data, packet.offset, packet.length, Charsets.UTF_8)
                val node = UdpBeaconParser.parseBeacon(text, senderIp) ?: continue
                if (node.targetApp.equals("synapse", ignoreCase = true)) {
                    onDiscovered(node)
                }
            }
        } catch (_: Exception) {
            // Si el socket no está disponible en el entorno actual, el usuario conserva el emparejamiento por QR/IP.
        } finally {
            runCatching { socket?.close() }
            runCatching {
                if (lock?.isHeld == true) {
                    lock.release()
                }
            }
        }
    }
}
