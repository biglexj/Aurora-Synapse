package com.biglexj.synapse.monitor

import android.annotation.SuppressLint
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import java.net.InetSocketAddress
import java.net.Socket
import kotlin.math.sqrt

const val AUDIO_SAMPLE_RATE = 48_000
const val AUDIO_CHANNELS = 1
const val AUDIO_SPEAKER_CHANNELS = 2
const val AUDIO_BITS = 16

object AudioStreamProtocol {
    fun encodeHello(magic: String, sampleRate: Int = AUDIO_SAMPLE_RATE, channels: Int = AUDIO_CHANNELS, bits: Int = AUDIO_BITS): ByteArray {
        require(magic.length == 4)
        return byteArrayOf(
            magic[0].code.toByte(),
            magic[1].code.toByte(),
            magic[2].code.toByte(),
            magic[3].code.toByte(),
            ((sampleRate ushr 24) and 0xFF).toByte(),
            ((sampleRate ushr 16) and 0xFF).toByte(),
            ((sampleRate ushr 8) and 0xFF).toByte(),
            (sampleRate and 0xFF).toByte(),
            ((channels ushr 8) and 0xFF).toByte(),
            (channels and 0xFF).toByte(),
            ((bits ushr 8) and 0xFF).toByte(),
            (bits and 0xFF).toByte(),
        )
    }

    fun computeRmsLevel(pcmLe16: ByteArray, length: Int): Float {
        val sampleCount = (length / 2).coerceAtLeast(1)
        var sumSq = 0.0
        var i = 0
        while (i + 1 < length) {
            val lo = pcmLe16[i].toInt() and 0xFF
            val hi = pcmLe16[i + 1].toInt()
            val sample = (hi shl 8) or lo
            val norm = sample / 32768.0
            sumSq += norm * norm
            i += 2
        }
        return (sqrt(sumSq / sampleCount) * 3.0).toFloat().coerceIn(0f, 1f)
    }
}

/**
 * Envía audio del micrófono del teléfono hacia Synapse PC (`SYNM` sobre TCP 49297),
 * donde `winmm` lo entrega al cable de audio virtual elegido (MIXLINE / Voicemod / VB-Cable).
 */
class PhoneMicStreamer {
    @Volatile
    private var activeSocket: Socket? = null

    @Volatile
    private var activeRecorder: AudioRecord? = null

    fun stop() {
        runCatching { activeRecorder?.stop() }
        runCatching { activeSocket?.close() }
    }

    @SuppressLint("MissingPermission")
    suspend fun stream(
        host: String,
        port: Int = SCREEN_STREAM_PORT,
        onConnected: (String) -> Unit,
        onLevel: (Float) -> Unit,
        onError: (String) -> Unit,
    ) = withContext(Dispatchers.IO) {
        val minBuf = AudioRecord.getMinBufferSize(
            AUDIO_SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) {
            onError("Este dispositivo no permite capturar audio a 48 kHz.")
            return@withContext
        }
        val chunkBytes = (AUDIO_SAMPLE_RATE / 50) * 2 // 20 ms -> 1920 bytes
        val bufferSize = maxOf(minBuf, chunkBytes * 4)

        var recorder: AudioRecord? = null
        val socket = Socket()
        activeSocket = socket
        try {
            recorder = AudioRecord(
                MediaRecorder.AudioSource.MIC,
                AUDIO_SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                bufferSize,
            )
            activeRecorder = recorder
            if (recorder.state != AudioRecord.STATE_INITIALIZED) {
                onError("No se pudo inicializar el micrófono.")
                return@withContext
            }

            socket.tcpNoDelay = true
            socket.soTimeout = 3000
            socket.connect(InetSocketAddress(host, port), 4000)
            val output = socket.getOutputStream()
            val input = socket.getInputStream()
            output.write(AudioStreamProtocol.encodeHello("SYNM"))
            output.flush()

            // Leer nombre real del destino en Windows (1 byte len + UTF-8).
            val targetName = runCatching {
                val len = input.read()
                if (len in 1..120) {
                    val nameBytes = ByteArray(len)
                    var readTotal = 0
                    while (readTotal < len) {
                        val r = input.read(nameBytes, readTotal, len - readTotal)
                        if (r <= 0) break
                        readTotal += r
                    }
                    String(nameBytes, 0, readTotal, Charsets.UTF_8)
                } else {
                    ""
                }
            }.getOrDefault("")
            socket.soTimeout = 0

            recorder.startRecording()
            onConnected(targetName)

            val chunk = ByteArray(chunkBytes)
            while (currentCoroutineContext().isActive) {
                val read = recorder.read(chunk, 0, chunk.size)
                if (read > 0) {
                    output.write(chunk, 0, read)
                    onLevel(AudioStreamProtocol.computeRmsLevel(chunk, read))
                } else if (read < 0) {
                    break
                }
            }
        } catch (e: Exception) {
            if (currentCoroutineContext().isActive) {
                onError(
                    com.biglexj.synapse.core.ConnectionErrorFormatter.format(
                        e,
                        "Se perdió el envío del micrófono al PC.",
                    ),
                )
            }
        } finally {
            if (activeRecorder === recorder) activeRecorder = null
            if (activeSocket === socket) activeSocket = null
            onLevel(0f)
            runCatching { recorder?.stop() }
            runCatching { recorder?.release() }
            runCatching { socket.close() }
        }
    }
}

/**
 * Recibe audio del PC (`SYNA` sobre TCP 49297) y lo reproduce en el parlante del teléfono
 * con baja latencia mediante `AudioTrack`.
 */
class PcSpeakerReceiver {
    @Volatile
    private var activeSocket: Socket? = null

    @Volatile
    private var activeTrack: AudioTrack? = null

    fun stop() {
        runCatching { activeTrack?.pause() }
        runCatching { activeTrack?.flush() }
        runCatching { activeTrack?.stop() }
        runCatching { activeSocket?.close() }
    }

    suspend fun play(
        host: String,
        port: Int = SCREEN_STREAM_PORT,
        onConnected: () -> Unit,
        onError: (String) -> Unit,
    ) = withContext(Dispatchers.IO) {
        val minBuf = AudioTrack.getMinBufferSize(
            AUDIO_SAMPLE_RATE,
            AudioFormat.CHANNEL_OUT_STEREO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf <= 0) {
            onError("No se pudo configurar el altavoz a 48 kHz.")
            return@withContext
        }

        var track: AudioTrack? = null
        val socket = Socket()
        activeSocket = socket
        try {
            socket.tcpNoDelay = true
            socket.soTimeout = 5000
            socket.connect(InetSocketAddress(host, port), 4000)
            val output = socket.getOutputStream()
            output.write(
                AudioStreamProtocol.encodeHello(
                    "SYNA",
                    sampleRate = AUDIO_SAMPLE_RATE,
                    channels = AUDIO_SPEAKER_CHANNELS,
                    bits = AUDIO_BITS,
                ),
            )
            output.flush()

            val input = socket.getInputStream()
            val ack = input.read()
            if (ack != 1) {
                onError("No hay salida de audio disponible en el PC (revisa el audio predeterminado o WASAPI).")
                return@withContext
            }

            socket.soTimeout = 0
            track = AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build(),
                )
                .setAudioFormat(
                    AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setSampleRate(AUDIO_SAMPLE_RATE)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                        .build(),
                )
                .setBufferSizeInBytes(maxOf(minBuf, 7680))
                .setTransferMode(AudioTrack.MODE_STREAM)
                .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                .build()
            activeTrack = track

            track.play()
            onConnected()

            val chunk = ByteArray(3840)
            while (currentCoroutineContext().isActive) {
                val read = input.read(chunk)
                if (read < 0) break
                if (read > 0) {
                    val aligned = read and 3.inv()
                    if (aligned > 0) {
                        track.write(chunk, 0, aligned)
                    }
                }
            }
        } catch (e: Exception) {
            if (currentCoroutineContext().isActive) {
                onError(
                    com.biglexj.synapse.core.ConnectionErrorFormatter.format(
                        e,
                        "Se perdió el audio del PC.",
                    ),
                )
            }
        } finally {
            if (activeTrack === track) activeTrack = null
            if (activeSocket === socket) activeSocket = null
            runCatching { track?.stop() }
            runCatching { track?.release() }
            runCatching { socket.close() }
        }
    }
}

/**
 * Escucha eventos `SYNF` desde Windows para detectar cuando el cursor entra en un campo de texto.
 */
class TextFocusWatcher {
    suspend fun watch(
        host: String,
        port: Int = SCREEN_STREAM_PORT,
        onFocusChanged: (Boolean) -> Unit,
    ) = withContext(Dispatchers.IO) {
        val socket = Socket()
        try {
            socket.tcpNoDelay = true
            socket.soTimeout = 0
            socket.connect(InetSocketAddress(host, port), 4000)
            val output = socket.getOutputStream()
            output.write(byteArrayOf('S'.code.toByte(), 'Y'.code.toByte(), 'N'.code.toByte(), 'F'.code.toByte()))
            output.flush()

            val input = socket.getInputStream()
            while (currentCoroutineContext().isActive) {
                val b = input.read()
                if (b < 0) break
                onFocusChanged(b == 1)
            }
        } catch (_: Exception) {
            // La detección de foco es opcional y no interrumpe el streaming del monitor.
        } finally {
            runCatching { socket.close() }
        }
    }
}
