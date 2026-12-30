package com.biglexj.synapse.monitor

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.core.content.FileProvider
import com.biglexj.synapse.BuildConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.EOFException
import java.io.File
import java.io.InputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.security.MessageDigest

data class ClipboardPacket(
    val kind: Byte,
    val payload: ByteArray,
) {
    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is ClipboardPacket) return false
        return kind == other.kind && payload.contentEquals(other.payload)
    }

    override fun hashCode(): Int = 31 * kind.toInt() + payload.contentHashCode()
}

/**
 * Protocolo binario del subcanal `SYNC` (puerto 49297) para sincronización bidireccional
 * de portapapeles (texto UTF-8 e imágenes PNG/JPEG hasta 8 MiB).
 */
object ClipboardSyncProtocol {
    const val MAGIC = "SYNC"
    const val VERSION = 1

    const val KIND_HEARTBEAT: Byte = 0
    const val KIND_TEXT: Byte = 1
    const val KIND_IMAGE: Byte = 2
    const val KIND_COMMAND: Byte = 3

    const val MAX_TEXT_BYTES = 1 * 1024 * 1024
    const val MAX_IMAGE_BYTES = 8 * 1024 * 1024
    const val MAX_COMMAND_BYTES = 256

    fun encodeHello(): ByteArray = byteArrayOf(
        'S'.code.toByte(),
        'Y'.code.toByte(),
        'N'.code.toByte(),
        'C'.code.toByte(),
        ((VERSION ushr 8) and 0xFF).toByte(),
        (VERSION and 0xFF).toByte(),
        0,
        0,
    )

    fun encodeMessage(kind: Byte, payload: ByteArray): ByteArray {
        val maxLen = maxPayloadForKind(kind)
        require(payload.size <= maxLen) { "Carga del portapapeles supera el límite ($maxLen bytes)." }
        val len = payload.size
        val out = ByteArray(5 + len)
        out[0] = kind
        out[1] = ((len ushr 24) and 0xFF).toByte()
        out[2] = ((len ushr 16) and 0xFF).toByte()
        out[3] = ((len ushr 8) and 0xFF).toByte()
        out[4] = (len and 0xFF).toByte()
        if (len > 0) {
            System.arraycopy(payload, 0, out, 5, len)
        }
        return out
    }

    fun readMessage(input: InputStream): ClipboardPacket? {
        val kindByte = input.read()
        if (kindByte < 0) return null
        val kind = kindByte.toByte()
        val data = DataInputStream(input)
        val len = try {
            data.readInt()
        } catch (_: EOFException) {
            return null
        }
        if (len < 0) {
            throw IllegalArgumentException("Longitud negativa en paquete SYNC.")
        }
        val maxLen = maxPayloadForKind(kind)
        if (len > maxLen) {
            throw IllegalArgumentException("Carga SYNC demasiado grande ($len > $maxLen bytes).")
        }
        val payload = ByteArray(len)
        if (len > 0) {
            data.readFully(payload)
        }
        return ClipboardPacket(kind, payload)
    }

    fun maxPayloadForKind(kind: Byte): Int = when (kind) {
        KIND_HEARTBEAT -> 0
        KIND_TEXT -> MAX_TEXT_BYTES
        KIND_IMAGE -> MAX_IMAGE_BYTES
        KIND_COMMAND -> MAX_COMMAND_BYTES
        else -> throw IllegalArgumentException("Tipo de paquete SYNC desconocido: $kind")
    }

    fun normalizeForDigest(kind: Byte, payload: ByteArray): ByteArray {
        if (kind != KIND_TEXT) return payload
        val normalized = String(payload, Charsets.UTF_8).replace("\r\n", "\n")
        return normalized.toByteArray(Charsets.UTF_8)
    }

    fun computeDigest(kind: Byte, payload: ByteArray): String {
        val md = MessageDigest.getInstance("SHA-256")
        md.update(kind)
        md.update(normalizeForDigest(kind, payload))
        return md.digest().joinToString("") { "%02x".format(it) }
    }
}

/**
 * Filtro anti-eco para evitar bucles infinitos PC ↔ Teléfono al escribir en el portapapeles local.
 */
class ClipboardEchoFilter(
    private val suppressWindowMs: Long = 1_500L,
) {
    private var lastRemoteDigest: String? = null
    private var lastLocalDigest: String? = null
    private var suppressUntilMs: Long = 0L

    @Synchronized
    fun shouldApplyRemote(digest: String): Boolean {
        if (digest.isBlank()) return false
        if (digest == lastRemoteDigest || digest == lastLocalDigest) return false
        return true
    }

    @Synchronized
    fun recordRemoteApplied(digest: String, nowMs: Long = System.currentTimeMillis()) {
        lastRemoteDigest = digest
        lastLocalDigest = digest
        suppressUntilMs = nowMs + suppressWindowMs
    }

    @Synchronized
    fun shouldSendLocal(digest: String, nowMs: Long = System.currentTimeMillis()): Boolean {
        if (digest.isBlank()) return false
        if (nowMs < suppressUntilMs) {
            // Ignora el eco inmediato causado por nuestra propia escritura al portapapeles.
            if (digest == lastRemoteDigest || digest == lastLocalDigest) return false
        }
        if (digest == lastRemoteDigest || digest == lastLocalDigest) {
            return false
        }
        lastLocalDigest = digest
        return true
    }

    @Synchronized
    fun reset() {
        lastRemoteDigest = null
        lastLocalDigest = null
        suppressUntilMs = 0L
    }
}

/**
 * Cliente persistente de portapapeles universal bidireccional (`SYNC` en TCP 49297).
 */
class ClipboardSyncClient {
    val echoFilter = ClipboardEchoFilter()

    @Volatile
    private var outbound: Channel<ClipboardPacket>? = null

    @Volatile
    private var activeSocket: Socket? = null

    fun stop() {
        outbound?.close()
        outbound = null
        runCatching { activeSocket?.close() }
        activeSocket = null
    }

    fun enqueueLocal(packet: ClipboardPacket): Boolean {
        val digest = ClipboardSyncProtocol.computeDigest(packet.kind, packet.payload)
        if (!echoFilter.shouldSendLocal(digest)) return false
        return outbound?.trySend(packet)?.isSuccess == true
    }

    fun captureLocalClipboard(context: Context): ClipboardPacket? {
        val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
        val clip = runCatching { manager.primaryClip }.getOrNull() ?: return null
        if (clip.itemCount <= 0) return null

        val desc = clip.description
        val mimeTypes = buildList {
            if (desc != null) {
                for (i in 0 until desc.mimeTypeCount) {
                    add(desc.getMimeType(i))
                }
            }
        }
        val descHasImage = mimeTypes.any { it.startsWith("image/", ignoreCase = true) }

        // 1. Preferir imagen si algún elemento del clip contiene una URI de imagen (incluidas capturas de pantalla).
        for (i in 0 until clip.itemCount) {
            val item = clip.getItemAt(i)
            val uri = item.uri ?: continue
            if (descHasImage || isImageClip(context, uri)) {
                val imageBytes = readAndEncodeImageUnderLimit(context, uri, ClipboardSyncProtocol.MAX_IMAGE_BYTES)
                if (imageBytes != null && imageBytes.isNotEmpty()) {
                    return ClipboardPacket(ClipboardSyncProtocol.KIND_IMAGE, imageBytes)
                }
                // No degradar una URI de imagen (`content://...`) a texto literal si aún no estuvo lista para leerse.
                if (item.text.isNullOrEmpty() && item.htmlText.isNullOrEmpty()) {
                    return null
                }
            }
        }

        // 2. Caso contrario, texto plano (incluye texto de enlaces compartidos o copiados).
        val firstItem = clip.getItemAt(0)
        val rawText = firstItem.text?.toString()
            ?: runCatching {
                if (firstItem.uri == null) firstItem.coerceToText(context)?.toString() else null
            }.getOrNull()
        if (!rawText.isNullOrEmpty()) {
            val utf8 = rawText.toByteArray(Charsets.UTF_8)
            if (utf8.size <= ClipboardSyncProtocol.MAX_TEXT_BYTES) {
                return ClipboardPacket(ClipboardSyncProtocol.KIND_TEXT, utf8)
            }
        }
        return null
    }

    fun encodeImageUriToPacket(context: Context, uri: Uri): ClipboardPacket? {
        val imageBytes = readAndEncodeImageUnderLimit(context, uri, ClipboardSyncProtocol.MAX_IMAGE_BYTES)
            ?: return null
        if (imageBytes.isEmpty()) return null
        return ClipboardPacket(ClipboardSyncProtocol.KIND_IMAGE, imageBytes)
    }

    fun applyRemotePacketToClipboard(context: Context, packet: ClipboardPacket): String? {
        val digest = ClipboardSyncProtocol.computeDigest(packet.kind, packet.payload)
        if (!echoFilter.shouldApplyRemote(digest)) return null

        val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
        return when (packet.kind) {
            ClipboardSyncProtocol.KIND_TEXT -> {
                val text = String(packet.payload, Charsets.UTF_8)
                if (text.isEmpty()) return null
                echoFilter.recordRemoteApplied(digest)
                manager.setPrimaryClip(ClipData.newPlainText("Synapse PC", text))
                val preview = text.trim().replace('\n', ' ').take(40)
                "Texto recibido del PC: «$preview»"
            }
            ClipboardSyncProtocol.KIND_IMAGE -> {
                val file = writeClipboardImageFile(context, packet.payload) ?: return null
                val uri = runCatching {
                    FileProvider.getUriForFile(context, "${BuildConfig.APPLICATION_ID}.fileprovider", file)
                }.getOrNull() ?: return null
                echoFilter.recordRemoteApplied(digest)
                manager.setPrimaryClip(ClipData.newUri(context.contentResolver, "Imagen de Synapse PC", uri))
                "Imagen recibida del PC (${packet.payload.size / 1024} KB)"
            }
            else -> null
        }
    }

    suspend fun runSession(
        host: String,
        port: Int = SCREEN_STREAM_PORT,
        onConnected: () -> Unit,
        onRemotePacket: (ClipboardPacket) -> Unit,
        onRemoteCommand: (String) -> Unit = {},
        onDisconnected: () -> Unit,
    ) = withContext(Dispatchers.IO) {
        val socket = Socket()
        val channel = Channel<ClipboardPacket>(capacity = 16)
        activeSocket = socket
        outbound = channel
        try {
            socket.tcpNoDelay = true
            socket.keepAlive = true
            socket.soTimeout = 4_000
            socket.connect(InetSocketAddress(host, port), 4_000)

            val output = socket.getOutputStream()
            val input = socket.getInputStream()
            output.write(ClipboardSyncProtocol.encodeHello())
            output.flush()

            val ack = input.read()
            if (ack != 1) {
                return@withContext
            }
            socket.soTimeout = 0
            onConnected()

            coroutineScope {
                val writerJob = launch(Dispatchers.IO) {
                    for (packet in channel) {
                        val raw = ClipboardSyncProtocol.encodeMessage(packet.kind, packet.payload)
                        val ok = runCatching {
                            output.write(raw)
                            output.flush()
                        }.isSuccess
                        if (!ok) break
                    }
                }
                val heartbeatJob = launch(Dispatchers.IO) {
                    while (isActive) {
                        delay(15_000L)
                        if (channel.trySend(ClipboardPacket(ClipboardSyncProtocol.KIND_HEARTBEAT, ByteArray(0))).isFailure) {
                            break
                        }
                    }
                }
                try {
                    while (currentCoroutineContext().isActive) {
                        val packet = ClipboardSyncProtocol.readMessage(input) ?: break
                        when (packet.kind) {
                            ClipboardSyncProtocol.KIND_TEXT,
                            ClipboardSyncProtocol.KIND_IMAGE,
                            -> onRemotePacket(packet)
                            ClipboardSyncProtocol.KIND_COMMAND -> {
                                val cmd = String(packet.payload, Charsets.UTF_8).trim()
                                if (cmd.isNotEmpty()) {
                                    onRemoteCommand(cmd)
                                }
                            }
                        }
                    }
                } finally {
                    heartbeatJob.cancel()
                    channel.close()
                    writerJob.cancel()
                }
            }
        } catch (_: Exception) {
            // Reconexión silenciosa gestionada por el ViewModel sin ensuciar la UI con errores crudos.
        } finally {
            if (outbound === channel) outbound = null
            if (activeSocket === socket) activeSocket = null
            channel.close()
            runCatching { socket.close() }
            onDisconnected()
        }
    }

    private fun isImageClip(context: Context, uri: Uri): Boolean {
        val resolved = runCatching { context.contentResolver.getType(uri) }.getOrNull()
        if (resolved != null && resolved.startsWith("image/", ignoreCase = true)) return true
        val rawUri = uri.toString().lowercase()
        return rawUri.contains("/images/") ||
            rawUri.contains("screenshot") ||
            rawUri.endsWith(".png") ||
            rawUri.endsWith(".jpg") ||
            rawUri.endsWith(".jpeg") ||
            rawUri.endsWith(".webp") ||
            rawUri.endsWith(".heic")
    }

    private fun openImageBytes(context: Context, uri: Uri, maxRawBytes: Int): ByteArray? {
        val resolver = context.contentResolver
        val stream = runCatching {
            resolver.openTypedAssetFileDescriptor(uri, "image/*", null)?.createInputStream()
        }.getOrNull()
            ?: runCatching { resolver.openInputStream(uri) }.getOrNull()
            ?: return null

        return runCatching {
            stream.use { input ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(16 * 1024)
                var total = 0
                while (true) {
                    val r = input.read(buf)
                    if (r < 0) break
                    total += r
                    if (total > maxRawBytes) return@use null
                    out.write(buf, 0, r)
                }
                out.toByteArray()
            }
        }.getOrNull()
    }

    private fun readAndEncodeImageUnderLimit(context: Context, uri: Uri, maxBytes: Int): ByteArray? {
        val raw = openImageBytes(context, uri, maxBytes * 3) ?: return null
        if (raw.isEmpty()) return null

        // Si ya es PNG o JPEG válido dentro del límite, enviarlo directo para máxima fidelidad.
        if (raw.size <= maxBytes && (isPngHeader(raw) || isJpegHeader(raw))) {
            return raw
        }

        // Re-codificar / reducir si es demasiado grande o es otro formato (HEIC/WEBP).
        val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(raw, 0, raw.size, opts)
        var sample = 1
        while (opts.outWidth / sample > 2560 || opts.outHeight / sample > 2560) {
            sample *= 2
        }
        val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sample }
        val bmp = runCatching { BitmapFactory.decodeByteArray(raw, 0, raw.size, decodeOpts) }.getOrNull()
            ?: return null
        return try {
            val out = ByteArrayOutputStream()
            bmp.compress(Bitmap.CompressFormat.PNG, 100, out)
            val png = out.toByteArray()
            if (png.size <= maxBytes) {
                png
            } else {
                out.reset()
                bmp.compress(Bitmap.CompressFormat.JPEG, 88, out)
                val jpg = out.toByteArray()
                if (jpg.size <= maxBytes) jpg else null
            }
        } finally {
            bmp.recycle()
        }
    }

    private fun writeClipboardImageFile(context: Context, bytes: ByteArray): File? {
        val dir = File(context.cacheDir, "clipboard_sync")
        if (!dir.exists() && !dir.mkdirs()) return null
        // Limpiar capturas antiguas para evitar acumulación en caché (máximo 5 archivos recientes).
        dir.listFiles()
            ?.sortedByDescending { it.lastModified() }
            ?.drop(4)
            ?.forEach { runCatching { it.delete() } }

        val ext = if (isJpegHeader(bytes)) "jpg" else "png"
        val file = File(dir, "synapse_clip_${System.currentTimeMillis()}.$ext")
        return runCatching {
            file.writeBytes(bytes)
            file
        }.getOrNull()
    }

    private fun isPngHeader(b: ByteArray): Boolean =
        b.size >= 8 &&
            b[0] == 0x89.toByte() &&
            b[1] == 0x50.toByte() &&
            b[2] == 0x4E.toByte() &&
            b[3] == 0x47.toByte()

    private fun isJpegHeader(b: ByteArray): Boolean =
        b.size >= 3 &&
            b[0] == 0xFF.toByte() &&
            b[1] == 0xD8.toByte() &&
            b[2] == 0xFF.toByte()
}
