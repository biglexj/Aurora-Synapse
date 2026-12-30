package com.biglexj.synapse.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import java.net.HttpURLConnection
import java.net.Inet4Address
import java.net.NetworkInterface
import java.net.URI
import java.net.URL
import java.util.Collections

object LanSubnetScanner {
    private const val CONNECT_TIMEOUT_MS = 300
    private const val READ_TIMEOUT_MS = 450
    private const val MAX_CONCURRENT_PROBES = 48

    fun extractHostFromAddress(raw: String): String {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return ""
        val withScheme = if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) {
            trimmed
        } else {
            "http://$trimmed"
        }
        return runCatching { URI(withScheme).host.orEmpty() }.getOrDefault("")
    }

    fun subnetCandidates(
        localIp: String,
        preferredHosts: List<String> = emptyList(),
    ): List<String> {
        val parts = localIp.trim().split('.')
        if (parts.size != 4) return emptyList()
        val octets = parts.map { it.toIntOrNull() ?: return emptyList() }
        if (octets.any { it !in 0..255 }) return emptyList()

        val prefix = "${octets[0]}.${octets[1]}.${octets[2]}"
        val selfHost = octets[3]
        val ordered = LinkedHashSet<String>(256)

        for (candidate in preferredHosts) {
            val host = extractHostFromAddress(candidate).ifBlank { candidate.trim() }
            if (host.isNotEmpty() && host != localIp && isValidIpv4(host)) {
                ordered.add(host)
            }
        }

        for (host in 1..254) {
            if (host != selfHost) {
                ordered.add("$prefix.$host")
            }
        }
        return ordered.toList()
    }

    fun parseStatusResponse(
        rawJson: String,
        ip: String,
        port: Int = SynapseLanParser.DEFAULT_PORT,
    ): DiscoveredPc? {
        val trimmed = rawJson.trim()
        if (!trimmed.startsWith("{") || ip.isBlank()) return null
        val app = extractJsonString(trimmed, "app")
        val protocol = extractJsonString(trimmed, "protocol")
        val status = extractJsonString(trimmed, "status")
        val isSynapse = app.equals("Synapse", ignoreCase = true) ||
            protocol.startsWith("synapse", ignoreCase = true)
        if (!isSynapse || (status.isNotEmpty() && !status.equals("online", ignoreCase = true))) {
            return null
        }
        val pcName = extractJsonString(trimmed, "pc_name").ifBlank { "PC Synapse" }
        return DiscoveredPc(
            deviceId = "synapse_desktop_${pcName.lowercase()}_$ip",
            deviceName = pcName,
            address = ip,
            port = port,
            targetApp = "synapse",
            capabilities = listOf("dispatch", "screen-stream"),
        )
    }

    fun localIpv4Addresses(): List<String> {
        val interfaces = runCatching {
            Collections.list(NetworkInterface.getNetworkInterfaces())
        }.getOrDefault(emptyList())

        val prioritized = mutableListOf<Pair<Int, String>>()
        for (iface in interfaces) {
            val up = runCatching { iface.isUp && !iface.isLoopback && !iface.isVirtual }.getOrDefault(false)
            if (!up) continue
            val name = iface.name.orEmpty().lowercase()
            if (name.startsWith("tun") ||
                name.startsWith("ppp") ||
                name.startsWith("rmnet") ||
                name.startsWith("ccmni") ||
                name.startsWith("dummy") ||
                name.startsWith("lo")
            ) {
                continue
            }
            val rank = when {
                name.startsWith("wlan") || name.startsWith("wifi") -> 0
                name.startsWith("eth") || name.startsWith("en") -> 1
                name.startsWith("ap") || name.startsWith("rndis") || name.startsWith("usb") -> 2
                else -> 3
            }
            val addrs = Collections.list(iface.inetAddresses)
            for (addr in addrs) {
                if (addr is Inet4Address && !addr.isLoopbackAddress && addr.isSiteLocalAddress) {
                    val ip = addr.hostAddress ?: continue
                    if (ip != "172.16.0.2") {
                        prioritized.add(rank to ip)
                    }
                }
            }
        }
        return prioritized
            .sortedBy { it.first }
            .map { it.second }
            .distinct()
    }

    suspend fun scan(
        preferredIp: String? = null,
        port: Int = SynapseLanParser.DEFAULT_PORT,
        onFound: (DiscoveredPc) -> Unit = {},
    ): List<DiscoveredPc> = withContext(Dispatchers.IO) {
        val found = Collections.synchronizedList(mutableListOf<DiscoveredPc>())
        val preferredHost = preferredIp?.let(::extractHostFromAddress).orEmpty()

        // Vía rápida: si ya teníamos una IP previa del PC, probarla primero (<50 ms en LAN).
        if (preferredHost.isNotEmpty() && isValidIpv4(preferredHost)) {
            probeHost(preferredHost, port)?.let { pc ->
                found.add(pc)
                onFound(pc)
            }
        }

        val localIps = localIpv4Addresses()
        if (localIps.isEmpty()) return@withContext found.toList()

        val candidates = LinkedHashSet<String>(256)
        for (localIp in localIps) {
            candidates.addAll(subnetCandidates(localIp))
        }
        if (preferredHost.isNotEmpty()) {
            candidates.remove(preferredHost)
        }

        val semaphore = Semaphore(MAX_CONCURRENT_PROBES)
        coroutineScope {
            candidates.map { ip ->
                async {
                    semaphore.withPermit {
                        probeHost(ip, port)?.let { pc ->
                            found.add(pc)
                            onFound(pc)
                        }
                    }
                }
            }.awaitAll()
        }

        found
            .distinctBy { it.address }
            .sortedBy { it.deviceName }
    }

    fun probeHost(ip: String, port: Int = SynapseLanParser.DEFAULT_PORT): DiscoveredPc? = runCatching {
        val conn = (URL("http://$ip:$port/status").openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = CONNECT_TIMEOUT_MS
            readTimeout = READ_TIMEOUT_MS
            setRequestProperty("Accept", "application/json")
        }
        try {
            if (conn.responseCode in 200..299) {
                val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
                parseStatusResponse(body, ip, port)
            } else {
                null
            }
        } finally {
            conn.disconnect()
        }
    }.getOrNull()

    private fun isValidIpv4(raw: String): Boolean {
        val parts = raw.split('.')
        return parts.size == 4 && parts.all { part ->
            val n = part.toIntOrNull()
            n != null && n in 0..255
        }
    }

    private fun extractJsonString(raw: String, key: String): String {
        val pattern = Regex("\"${Regex.escape(key)}\"\\s*:\\s*\"((?:\\\\.|[^\"])*)\"")
        return pattern.find(raw)?.groupValues?.get(1)?.trim().orEmpty()
    }
}
