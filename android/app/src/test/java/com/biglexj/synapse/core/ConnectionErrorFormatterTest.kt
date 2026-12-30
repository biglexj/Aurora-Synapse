package com.biglexj.synapse.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import java.net.ConnectException
import java.net.SocketTimeoutException

class ConnectionErrorFormatterTest {

    @Test
    fun hidesRawLoopbackEconnrefusedDetails() {
        val raw = "failed to connect to /127.0.0.1 (port 49297) from /127.0.0.1 (port 53998) after 4500ms: isConnected failed: ECONNREFUSED (Connection refused)"
        val result = ConnectionErrorFormatter.format(ConnectException(raw), "Error de conexión.")
        assertEquals(
            "El PC no respondió por USB. Comprueba que Synapse esté abierto en tu equipo.",
            result,
        )
        assertFalse(result.contains("127.0.0.1"))
        assertFalse(result.contains("ECONNREFUSED"))
    }

    @Test
    fun hidesRawLanTimeoutDetails() {
        val raw = "failed to connect to /192.168.1.121 (port 49295) from /192.168.1.103 (port 41904) after 4000ms"
        val result = ConnectionErrorFormatter.format(SocketTimeoutException(raw), "Error de conexión.")
        assertEquals(
            "No se recibió respuesta del PC. Comprueba que siga encendido y en la misma red.",
            result,
        )
        assertFalse(result.contains("192.168.1.121"))
        assertFalse(result.contains("49295"))
    }

    @Test
    fun preservesHumanSpanishServerErrors() {
        val result = ConnectionErrorFormatter.formatMessage(
            "El código de vinculación caducó. Genera uno nuevo en el PC.",
            "Error",
        )
        assertEquals("El código de vinculación caducó. Genera uno nuevo en el PC.", result)
    }
}
