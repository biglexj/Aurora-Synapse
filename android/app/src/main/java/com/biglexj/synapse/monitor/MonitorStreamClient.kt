package com.biglexj.synapse.monitor

import android.media.MediaCodec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.DataInputStream
import java.net.InetSocketAddress
import java.net.Socket

const val SCREEN_STREAM_PORT = 49297

data class StreamHeader(
    val version: Int,
    val flags: Int,
    val width: Int,
    val height: Int,
)

data class PhoneDisplaySpec(
    val maxEdge: Int,
    val minEdge: Int,
    val refreshFps: Int,
)

data class TextDiff(
    val backspaces: Int,
    val insertion: String,
)

data class TouchContact(
    val id: Int,
    val action: Int,
    val xNorm: Int,
    val yNorm: Int,
)

object StreamInputProtocol {
    const val TOUCH_ACTION_DOWN = 1
    const val TOUCH_ACTION_UPDATE = 2
    const val TOUCH_ACTION_UP = 3
    const val TOUCH_ACTION_CANCEL = 4
    fun computeTextDiff(previous: String, current: String): TextDiff {
        var prefix = 0
        val minLen = minOf(previous.length, current.length)
        while (prefix < minLen && previous[prefix] == current[prefix]) {
            prefix++
        }
        return TextDiff(
            backspaces = previous.length - prefix,
            insertion = current.substring(prefix),
        )
    }

    const val MOD_CTRL = 0x01
    const val MOD_ALT = 0x02
    const val MOD_SHIFT = 0x04
    const val MOD_WIN = 0x08

    const val VK_BACK = 0x08
    const val VK_TAB = 0x09
    const val VK_RETURN = 0x0D
    const val VK_ESCAPE = 0x1B
    const val VK_SPACE = 0x20
    const val VK_END = 0x23
    const val VK_HOME = 0x24
    const val VK_LEFT = 0x25
    const val VK_UP = 0x26
    const val VK_RIGHT = 0x27
    const val VK_DOWN = 0x28
    const val VK_DELETE = 0x2E
    const val VK_A = 0x41
    const val VK_C = 0x43
    const val VK_V = 0x56
    const val VK_X = 0x58
    const val VK_Y = 0x59
    const val VK_Z = 0x5A
    const val VK_LWIN = 0x5B

    fun encodeTextFrame(text: String): ByteArray {
        val utf8 = text.toByteArray(Charsets.UTF_8)
        if (utf8.isEmpty()) return ByteArray(0)
        val capped = if (utf8.size > 512) utf8.copyOf(512) else utf8
        val out = ByteArray(7 + capped.size)
        out[0] = 'S'.code.toByte()
        out[1] = 'Y'.code.toByte()
        out[2] = 'N'.code.toByte()
        out[3] = 'I'.code.toByte()
        out[4] = 1
        out[5] = ((capped.size ushr 8) and 0xFF).toByte()
        out[6] = (capped.size and 0xFF).toByte()
        System.arraycopy(capped, 0, out, 7, capped.size)
        return out
    }

    fun encodeKeyFrame(vk: Int, modifiers: Int = 0): ByteArray {
        val out = ByteArray(8)
        out[0] = 'S'.code.toByte()
        out[1] = 'Y'.code.toByte()
        out[2] = 'N'.code.toByte()
        out[3] = 'I'.code.toByte()
        out[4] = 2
        out[5] = (modifiers and 0xFF).toByte()
        out[6] = ((vk ushr 8) and 0xFF).toByte()
        out[7] = (vk and 0xFF).toByte()
        return out
    }

    fun encodeMouseClickFrame(button: Int, xNorm: Int, yNorm: Int): ByteArray {
        val cx = xNorm.coerceIn(0, 65535)
        val cy = yNorm.coerceIn(0, 65535)
        val out = ByteArray(10)
        out[0] = 'S'.code.toByte()
        out[1] = 'Y'.code.toByte()
        out[2] = 'N'.code.toByte()
        out[3] = 'I'.code.toByte()
        out[4] = 3
        out[5] = (button and 0xFF).toByte()
        out[6] = ((cx ushr 8) and 0xFF).toByte()
        out[7] = (cx and 0xFF).toByte()
        out[8] = ((cy ushr 8) and 0xFF).toByte()
        out[9] = (cy and 0xFF).toByte()
        return out
    }

    fun encodeTouchFrame(contacts: List<TouchContact>): ByteArray {
        val limited = contacts.take(10)
        if (limited.isEmpty()) return ByteArray(0)
        val out = ByteArray(6 + limited.size * 6)
        out[0] = 'S'.code.toByte()
        out[1] = 'Y'.code.toByte()
        out[2] = 'N'.code.toByte()
        out[3] = 'I'.code.toByte()
        out[4] = 4
        out[5] = (limited.size and 0xFF).toByte()
        var offset = 6
        for (c in limited) {
            val cx = c.xNorm.coerceIn(0, 65535)
            val cy = c.yNorm.coerceIn(0, 65535)
            out[offset] = (c.id.coerceIn(0, 9) and 0xFF).toByte()
            out[offset + 1] = (c.action and 0xFF).toByte()
            out[offset + 2] = ((cx ushr 8) and 0xFF).toByte()
            out[offset + 3] = (cx and 0xFF).toByte()
            out[offset + 4] = ((cy ushr 8) and 0xFF).toByte()
            out[offset + 5] = (cy and 0xFF).toByte()
            offset += 6
        }
        return out
    }
}

object StreamProtocol {
    const val HEADER_SIZE = 16

    fun encodeClientHello(spec: PhoneDisplaySpec): ByteArray {
        val maxE = spec.maxEdge.coerceIn(320, 16384)
        val minE = spec.minEdge.coerceIn(240, 16384)
        val fps = spec.refreshFps.coerceIn(30, 240)
        return byteArrayOf(
            'S'.code.toByte(),
            'Y'.code.toByte(),
            'N'.code.toByte(),
            'H'.code.toByte(),
            ((maxE ushr 8) and 0xFF).toByte(),
            (maxE and 0xFF).toByte(),
            ((minE ushr 8) and 0xFF).toByte(),
            (minE and 0xFF).toByte(),
            ((fps ushr 8) and 0xFF).toByte(),
            (fps and 0xFF).toByte(),
        )
    }

    fun parseHeader(bytes: ByteArray): Result<StreamHeader> {
        if (bytes.size < HEADER_SIZE) {
            return Result.failure(IllegalArgumentException("Cabecera incompleta."))
        }
        if (bytes[0] != 'S'.code.toByte() ||
            bytes[1] != 'Y'.code.toByte() ||
            bytes[2] != 'N'.code.toByte() ||
            bytes[3] != 'S'.code.toByte()
        ) {
            return Result.failure(IllegalArgumentException("Cabecera de stream inválida."))
        }
        val version = u16Be(bytes, 4)
        if (version != 1) {
            return Result.failure(IllegalArgumentException("Versión de stream no soportada: $version"))
        }
        val flags = u16Be(bytes, 6)
        val width = u32Be(bytes, 8)
        val height = u32Be(bytes, 12)
        if (width <= 0 || height <= 0 || width > 8192 || height > 8192) {
            return Result.failure(IllegalArgumentException("Dimensiones inválidas: ${width}x${height}"))
        }
        return Result.success(StreamHeader(version, flags, width, height))
    }

    private fun u16Be(b: ByteArray, o: Int): Int =
        ((b[o].toInt() and 0xFF) shl 8) or (b[o + 1].toInt() and 0xFF)

    private fun u32Be(b: ByteArray, o: Int): Int =
        ((b[o].toInt() and 0xFF) shl 24) or
            ((b[o + 1].toInt() and 0xFF) shl 16) or
            ((b[o + 2].toInt() and 0xFF) shl 8) or
            (b[o + 3].toInt() and 0xFF)
}

/**
 * Divide un flujo continuo H.264 Annex-B en NAL units completas con su start code.
 */
class AnnexBNalSplitter {
    private var buffer = ByteArray(0)

    fun feed(chunk: ByteArray, length: Int = chunk.size): List<ByteArray> {
        if (length <= 0) return emptyList()
        val merged = ByteArray(buffer.size + length)
        System.arraycopy(buffer, 0, merged, 0, buffer.size)
        System.arraycopy(chunk, 0, merged, buffer.size, length)

        val positions = findStartCodes(merged)
        if (positions.size < 2) {
            buffer = merged
            return emptyList()
        }

        val units = ArrayList<ByteArray>(positions.size - 1)
        for (i in 0 until positions.size - 1) {
            val start = positions[i]
            val end = positions[i + 1]
            if (end > start) {
                units.add(merged.copyOfRange(start, end))
            }
        }
        val tailStart = positions.last()
        buffer = merged.copyOfRange(tailStart, merged.size)
        return units
    }

    fun reset() {
        buffer = ByteArray(0)
    }

    companion object {
        fun nalType(nalWithStartCode: ByteArray): Int {
            val offset = when {
                nalWithStartCode.size > 4 &&
                    nalWithStartCode[0] == 0.toByte() &&
                    nalWithStartCode[1] == 0.toByte() &&
                    nalWithStartCode[2] == 0.toByte() &&
                    nalWithStartCode[3] == 1.toByte() -> 4
                nalWithStartCode.size > 3 &&
                    nalWithStartCode[0] == 0.toByte() &&
                    nalWithStartCode[1] == 0.toByte() &&
                    nalWithStartCode[2] == 1.toByte() -> 3
                else -> 0
            }
            return if (offset < nalWithStartCode.size) {
                nalWithStartCode[offset].toInt() and 0x1F
            } else {
                0
            }
        }

        private fun findStartCodes(data: ByteArray): List<Int> {
            val result = ArrayList<Int>()
            var i = 0
            while (i + 2 < data.size) {
                if (data[i] == 0.toByte() && data[i + 1] == 0.toByte()) {
                    if (data[i + 2] == 1.toByte()) {
                        result.add(i)
                        i += 3
                        continue
                    }
                    if (i + 3 < data.size && data[i + 2] == 0.toByte() && data[i + 3] == 1.toByte()) {
                        result.add(i)
                        i += 4
                        continue
                    }
                }
                i++
            }
            return result
        }
    }
}

class MonitorStreamClient {
    @Volatile
    private var outboundChannel: Channel<ByteArray>? = null

    fun enqueueInputFrame(frame: ByteArray) {
        if (frame.isEmpty()) return
        outboundChannel?.trySend(frame)
    }

    suspend fun receive(
        host: String,
        port: Int,
        displaySpec: PhoneDisplaySpec,
        decoder: H264SurfaceDecoder,
        onHeader: (StreamHeader) -> Unit,
        onError: (String) -> Unit,
    ) = withContext(Dispatchers.IO) {
        val socket = Socket()
        val channel = Channel<ByteArray>(capacity = 128)
        outboundChannel = channel
        try {
            socket.tcpNoDelay = true
            socket.keepAlive = true
            socket.receiveBufferSize = 256 * 1024
            socket.soTimeout = 0
            socket.connect(InetSocketAddress(host, port), 4500)

            val output = socket.getOutputStream()
            // Anunciar la calidad nativa de la pantalla del teléfono antes de arrancar ffmpeg.
            output.write(StreamProtocol.encodeClientHello(displaySpec))
            output.flush()

            val input = DataInputStream(socket.getInputStream())
            val headerBytes = ByteArray(StreamProtocol.HEADER_SIZE)
            input.readFully(headerBytes)
            val header = StreamProtocol.parseHeader(headerBytes).getOrElse { err ->
                onError(err.message ?: "Cabecera inválida.")
                return@withContext
            }

            onHeader(header)
            decoder.configureStream(header.width, header.height)

            coroutineScope {
                val writerJob = launch(Dispatchers.IO) {
                    for (packet in channel) {
                        val ok = runCatching {
                            output.write(packet)
                            output.flush()
                        }.isSuccess
                        if (!ok) break
                    }
                }

                try {
                    val splitter = AnnexBNalSplitter()
                    val chunk = ByteArray(64 * 1024)
                    while (currentCoroutineContext().isActive) {
                        val read = input.read(chunk)
                        if (read < 0) break
                        if (read == 0) continue
                        val units = splitter.feed(chunk, read)
                        for (nal in units) {
                            val nalType = AnnexBNalSplitter.nalType(nal)
                            // Ignorar AUD (9), SEI (6), Filler Data (12) y otros NAL no decodificables
                            // que provocan parpadeo en MediaCodec cuando la pantalla o un video está pausado.
                            if (nalType !in intArrayOf(1, 5, 7, 8)) continue
                            val flags = when (nalType) {
                                7, 8 -> MediaCodec.BUFFER_FLAG_CODEC_CONFIG
                                5 -> MediaCodec.BUFFER_FLAG_KEY_FRAME
                                else -> 0
                            }
                            val ptsUs = if (nalType == 1 || nalType == 5) System.nanoTime() / 1000L else 0L
                            decoder.queueAccessUnit(nal, ptsUs, flags)
                        }
                    }
                } finally {
                    channel.close()
                    writerJob.cancel()
                }
            }
        } catch (e: Exception) {
            if (currentCoroutineContext().isActive) {
                onError(
                    com.biglexj.synapse.core.ConnectionErrorFormatter.format(
                        e,
                        "Se perdió la conexión con el monitor del PC.",
                    ),
                )
            }
        } finally {
            if (outboundChannel === channel) {
                outboundChannel = null
            }
            channel.close()
            runCatching { socket.close() }
        }
    }
}
