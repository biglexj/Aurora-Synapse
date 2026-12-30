package com.biglexj.synapse.core

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.net.URLDecoder

data class PairingQrPayload(
    val address: String,
    val ticket: String,
)

data class ClaimResult(
    val token: String,
    val pcName: String,
    val expiresInSeconds: Long,
)

data class PairedStatus(
    val linked: Boolean,
    val pcName: String,
    val expiresInSeconds: Long,
    val mirrorActive: Boolean = false,
)

data class DispatchResult(
    val success: Boolean,
    val message: String,
)

data class MirrorToggleResult(
    val success: Boolean,
    val active: Boolean,
    val message: String,
)

object SynapseLanParser {
    const val DEFAULT_PORT = 49295

    fun parsePairingQr(raw: String): Result<PairingQrPayload> {
        val trimmed = raw.trim()
        val uri = runCatching { URI(trimmed) }.getOrNull()
            ?: return Result.failure(IllegalArgumentException("Formato de QR inválido."))
        if (uri.scheme != "aurora-synapse" || uri.host != "pair") {
            return Result.failure(IllegalArgumentException("El QR no corresponde a Synapse."))
        }
        val params = parseQueryParams(uri.rawQuery.orEmpty())
        val addressRaw = params["address"]
            ?: return Result.failure(IllegalArgumentException("El QR no incluye la dirección del PC."))
        val ticket = params["ticket"]
            ?: return Result.failure(IllegalArgumentException("El QR no incluye el ticket temporal."))
        if (ticket.length != 64 || !ticket.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) {
            return Result.failure(IllegalArgumentException("Ticket de vinculación inválido."))
        }
        val normalized = normalizeBaseUrl(addressRaw)
            .getOrElse { return Result.failure(it) }
        return Result.success(PairingQrPayload(normalized, ticket))
    }

    fun normalizeBaseUrl(raw: String): Result<String> {
        val trimmed = raw.trim().trimEnd('/')
        if (trimmed.isEmpty()) {
            return Result.failure(IllegalArgumentException("Ingresa la dirección IP del PC."))
        }
        val withScheme = if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) {
            trimmed
        } else {
            "http://$trimmed"
        }
        val uri = runCatching { URI(withScheme) }.getOrNull()
            ?: return Result.failure(IllegalArgumentException("Dirección inválida: $raw"))
        val host = uri.host
            ?: return Result.failure(IllegalArgumentException("Falta el host en la dirección: $raw"))
        val port = if (uri.port > 0) uri.port else DEFAULT_PORT
        return Result.success("${uri.scheme}://$host:$port")
    }

    private fun parseQueryParams(rawQuery: String): Map<String, String> {
        if (rawQuery.isEmpty()) return emptyMap()
        return buildMap {
            for (pair in rawQuery.split('&')) {
                val idx = pair.indexOf('=')
                if (idx > 0) {
                    val key = URLDecoder.decode(pair.substring(0, idx), Charsets.UTF_8.name())
                    val value = URLDecoder.decode(pair.substring(idx + 1), Charsets.UTF_8.name())
                    put(key, value)
                }
            }
        }
    }
}

class SynapseLanClient {
    fun checkStatus(baseUrl: String): Result<String> {
        val normalized = SynapseLanParser.normalizeBaseUrl(baseUrl).getOrElse { return Result.failure(it) }
        return request("GET", "$normalized/status", null, null).mapCatching { body ->
            val json = JSONObject(body)
            val version = json.optString("version", "")
            if (version.isNotEmpty()) "En línea · v$version" else "En línea"
        }
    }

    fun claimPairing(payload: PairingQrPayload, deviceName: String): Result<ClaimResult> {
        val body = JSONObject()
            .put("ticket", payload.ticket)
            .put("device_name", deviceName.take(80).ifBlank { "Android" })
            .toString()
        return request("POST", "${payload.address}/pair/claim", body, null).mapCatching { raw ->
            val json = JSONObject(raw)
            if (!json.optBoolean("success", false)) {
                throw IllegalStateException(json.optString("error", "No se pudo vincular con el PC."))
            }
            ClaimResult(
                token = json.getString("token"),
                pcName = json.optString("pc_name", "PC Synapse"),
                expiresInSeconds = json.optLong("expires_in", 43200L),
            )
        }
    }

    fun claimPairingCode(baseUrl: String, code: String, deviceName: String): Result<ClaimResult> {
        val normalized = SynapseLanParser.normalizeBaseUrl(baseUrl).getOrElse { return Result.failure(it) }
        val cleanCode = code.filter { it.isDigit() }
        if (cleanCode.length != 6) {
            return Result.failure(IllegalArgumentException("Ingresa el código de 6 dígitos del PC."))
        }
        val body = JSONObject()
            .put("code", cleanCode)
            .put("device_name", deviceName.take(80).ifBlank { "Android" })
            .toString()
        return request("POST", "$normalized/pair/claim", body, null).mapCatching { raw ->
            val json = JSONObject(raw)
            if (!json.optBoolean("success", false)) {
                throw IllegalStateException(json.optString("error", "Código incorrecto o caducado."))
            }
            ClaimResult(
                token = json.getString("token"),
                pcName = json.optString("pc_name", "PC Synapse"),
                expiresInSeconds = json.optLong("expires_in", 31536000L),
            )
        }
    }

    fun pairedStatus(baseUrl: String, token: String): Result<PairedStatus> {
        val normalized = SynapseLanParser.normalizeBaseUrl(baseUrl).getOrElse { return Result.failure(it) }
        return request("GET", "$normalized/paired/status", null, token).mapCatching { raw ->
            val json = JSONObject(raw)
            PairedStatus(
                linked = json.optBoolean("linked", false),
                pcName = json.optString("pc_name", "PC Synapse"),
                expiresInSeconds = json.optLong("expires_in", 0L),
                mirrorActive = json.optBoolean("mirror_active", false),
            )
        }
    }

    fun dispatch(
        baseUrl: String,
        token: String,
        appId: String,
        content: String,
    ): Result<DispatchResult> {
        val normalized = SynapseLanParser.normalizeBaseUrl(baseUrl).getOrElse { return Result.failure(it) }
        val body = JSONObject()
            .put("app_id", appId)
            .put("content", content)
            .toString()
        return request("POST", "$normalized/paired/dispatch", body, token).mapCatching { raw ->
            val json = JSONObject(raw)
            DispatchResult(
                success = json.optBoolean("success", false),
                message = json.optString("message", json.optString("error", "Respuesta sin detalle")),
            )
        }
    }

    fun toggleMirrorOnPc(
        baseUrl: String,
        token: String,
        action: String = "toggle",
    ): Result<MirrorToggleResult> {
        val normalized = SynapseLanParser.normalizeBaseUrl(baseUrl).getOrElse { return Result.failure(it) }
        val body = JSONObject()
            .put("action", action)
            .toString()
        return request("POST", "$normalized/paired/mirror", body, token).mapCatching { raw ->
            val json = JSONObject(raw)
            MirrorToggleResult(
                success = json.optBoolean("success", false),
                active = json.optBoolean("active", false),
                message = json.optString("message", json.optString("error", "Respuesta sin detalle")),
            )
        }
    }

    fun fetchPcWallpaper(baseUrl: String): Result<ByteArray> = runCatching {
        val normalized = SynapseLanParser.normalizeBaseUrl(baseUrl).getOrThrow()
        val conn = (URL("$normalized/wallpaper").openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 3500
            readTimeout = 5000
            setRequestProperty("Accept", "image/png")
        }
        try {
            if (conn.responseCode !in 200..299) {
                throw IllegalStateException("HTTP ${conn.responseCode}")
            }
            conn.inputStream.use { it.readBytes() }
        } finally {
            conn.disconnect()
        }
    }

    private fun request(
        method: String,
        url: String,
        jsonBody: String?,
        bearerToken: String?,
    ): Result<String> = runCatching {
        val conn = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 4000
            readTimeout = 6000
            setRequestProperty("Accept", "application/json")
            if (bearerToken != null) {
                setRequestProperty("Authorization", "Bearer $bearerToken")
            }
            if (jsonBody != null) {
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
            }
        }
        try {
            if (jsonBody != null) {
                conn.outputStream.use { it.write(jsonBody.toByteArray(Charsets.UTF_8)) }
            }
            val code = conn.responseCode
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val text = stream?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
            if (code !in 200..299) {
                val errMsg = runCatching { JSONObject(text).optString("error") }
                    .getOrNull()
                    ?.takeIf { it.isNotBlank() }
                    ?: "HTTP $code"
                throw IllegalStateException(errMsg)
            }
            text
        } finally {
            conn.disconnect()
        }
    }
}
