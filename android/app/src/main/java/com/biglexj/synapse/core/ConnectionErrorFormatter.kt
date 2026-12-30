package com.biglexj.synapse.core

import java.io.EOFException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

/**
 * Traduce excepciones técnicas de red/sockets a mensajes claros y breves en español
 * para la interfaz de usuario, evitando exponer direcciones, puertos o trazas de Java.
 */
object ConnectionErrorFormatter {

    fun format(error: Throwable?, fallback: String): String {
        if (error == null) return fallback
        val msg = error.message.orEmpty()
        return when (error) {
            is SocketTimeoutException ->
                "No se recibió respuesta del PC. Comprueba que siga encendido y en la misma red."
            is UnknownHostException, is NoRouteToHostException ->
                "No se pudo ubicar el PC en la red local."
            is ConnectException -> formatConnectMessage(msg)
            is EOFException -> "Se perdió la conexión con el PC."
            is SocketException -> formatFromRaw(msg, fallback)
            else -> formatFromRaw(msg, fallback)
        }
    }

    fun formatMessage(rawMessage: String?, fallback: String): String {
        if (rawMessage.isNullOrBlank()) return fallback
        return formatFromRaw(rawMessage, fallback)
    }

    private fun formatConnectMessage(raw: String): String {
        val lower = raw.lowercase()
        return if (lower.contains("127.0.0.1") || lower.contains("localhost")) {
            "El PC no respondió por USB. Comprueba que Synapse esté abierto en tu equipo."
        } else {
            "No se pudo conectar con el PC. Comprueba que Synapse esté abierto en tu equipo."
        }
    }

    private fun formatFromRaw(raw: String, fallback: String): String {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return fallback
        val lower = trimmed.lowercase()

        return when {
            lower.contains("econnrefused") || lower.contains("connection refused") ->
                formatConnectMessage(trimmed)
            lower.contains("failed to connect to") && (lower.contains("after ") || lower.contains("timed out")) ->
                if (lower.contains("127.0.0.1")) {
                    "El PC no respondió por USB. Comprueba que Synapse esté abierto en tu equipo."
                } else {
                    "No se recibió respuesta del PC. Comprueba que Synapse esté abierto y en la misma red."
                }
            lower.contains("failed to connect to") ->
                formatConnectMessage(trimmed)
            lower.contains("timed out") || lower.contains("etimedout") ->
                "No se recibió respuesta del PC. Comprueba que siga encendido y en la misma red."
            lower.contains("ehostunreach") || lower.contains("enetunreach") || lower.contains("network is unreachable") ->
                "El PC no es accesible desde esta red."
            lower.contains("econnreset") || lower.contains("connection reset") ||
                lower.contains("broken pipe") || lower.contains("epipe") ||
                lower.contains("software caused connection abort") ||
                lower.contains("socket closed") || lower.contains("unexpected end of stream") ->
                "Se perdió la conexión con el PC."
            // Si aún parece un mensaje crudo de socket con IP/puerto interno, ocultarlo con el mensaje amigable.
            lower.contains("isconnected failed") || lower.contains("(port 4929") ->
                fallback
            else -> trimmed
        }
    }
}
