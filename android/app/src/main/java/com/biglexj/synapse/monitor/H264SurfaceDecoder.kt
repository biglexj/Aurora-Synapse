package com.biglexj.synapse.monitor

import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Process
import android.view.Surface
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Decodificador H.264 de ultra baja latencia respaldado por hardware (MediaCodec -> Surface).
 *
 * Incluye un hilo dedicado de vaciado de salida (`dequeueOutputBuffer`) para presentar cada
 * fotograma inmediatamente al terminar en la GPU (~1-2 ms), sin esperar al siguiente paquete TCP.
 */
class H264SurfaceDecoder {
    private var codec: MediaCodec? = null
    private var drainThread: Thread? = null
    private var drainFlag: AtomicBoolean? = null
    private var activeSurface: Surface? = null
    private var videoWidth: Int = 0
    private var videoHeight: Int = 0
    private var cachedSps: ByteArray? = null
    private var cachedPps: ByteArray? = null
    private var cachedIdr: ByteArray? = null

    @Synchronized
    fun attachSurface(surface: Surface?) {
        if (surface == null || !surface.isValid) {
            activeSurface = null
            releaseCodecOnly()
            return
        }
        // Evitar llamadas redundantes a setOutputSurface con la misma superficie (surfaceChanged).
        if (activeSurface === surface && codec != null) {
            return
        }
        activeSurface = surface

        val existing = codec
        if (existing != null) {
            val swapped = runCatching {
                existing.setOutputSurface(surface)
            }.isSuccess
            if (swapped) return
            releaseCodecOnly()
        }

        if (videoWidth > 0 && videoHeight > 0) {
            startCodecLocked(surface, videoWidth, videoHeight)
        }
    }

    /** Desvincula solo si la superficie destruida sigue siendo la activa (evita pantalla negra al cambiar Home ↔ Pantalla completa). */
    @Synchronized
    fun detachSurface(surface: Surface) {
        if (activeSurface !== surface) return
        activeSurface = null
        releaseCodecOnly()
    }

    @Synchronized
    fun configureStream(width: Int, height: Int, surface: Surface? = activeSurface) {
        val dimsChanged = width != videoWidth || height != videoHeight
        videoWidth = width
        videoHeight = height
        if (surface != null && surface.isValid) {
            activeSurface = surface
        }
        val targetSurface = activeSurface
        if (targetSurface == null || !targetSurface.isValid) {
            if (dimsChanged) releaseCodecOnly()
            return
        }
        if (codec == null || dimsChanged) {
            startCodecLocked(targetSurface, width, height)
        }
    }

    private fun startCodecLocked(surface: Surface, width: Int, height: Int) {
        releaseCodecOnly()
        runCatching {
            val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height).apply {
                setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, maxOf(width * height, 1024 * 1024))
                setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
                setInteger(MediaFormat.KEY_PRIORITY, 0)
                setInteger(MediaFormat.KEY_OPERATING_RATE, Short.MAX_VALUE.toInt())
                setInteger("vdec-lowlatency", 1)
                setInteger("vendor.mtk.ext.dec.low-latency.enable", 1)
                setInteger("vendor.qti-ext-dec-low-latency.enable", 1)
            }
            val instance = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            instance.configure(format, surface, null, 0)
            instance.start()
            codec = instance

            val running = AtomicBoolean(true)
            drainFlag = running
            drainThread = Thread({
                runCatching { Process.setThreadPriority(Process.THREAD_PRIORITY_DISPLAY) }
                val info = MediaCodec.BufferInfo()
                while (running.get()) {
                    val outIndex = try {
                        instance.dequeueOutputBuffer(info, 8_000L)
                    } catch (_: Exception) {
                        break
                    }
                    if (outIndex >= 0) {
                        try {
                            instance.releaseOutputBuffer(outIndex, System.nanoTime())
                        } catch (_: Exception) {
                            break
                        }
                    }
                }
            }, "synapse-h264-drain").apply {
                isDaemon = true
                start()
            }

            cachedSps?.let { queueInternalLocked(instance, it, 0L, MediaCodec.BUFFER_FLAG_CODEC_CONFIG) }
            cachedPps?.let { queueInternalLocked(instance, it, 0L, MediaCodec.BUFFER_FLAG_CODEC_CONFIG) }
            cachedIdr?.let { queueInternalLocked(instance, it, 0L, MediaCodec.BUFFER_FLAG_KEY_FRAME) }
        }
    }

    @Synchronized
    fun queueAccessUnit(data: ByteArray, presentationTimeUs: Long, flags: Int = 0) {
        val nalType = AnnexBNalSplitter.nalType(data)
        if (nalType !in intArrayOf(1, 5, 7, 8)) return // Ignorar AUD (9), SEI (6), Filler (12), etc.
        when (nalType) {
            7 -> cachedSps = data.copyOf()
            8 -> cachedPps = data.copyOf()
            5 -> cachedIdr = data.copyOf()
        }
        if (codec == null) {
            val s = activeSurface
            if (s != null && s.isValid && videoWidth > 0 && videoHeight > 0) {
                startCodecLocked(s, videoWidth, videoHeight)
            }
        }
        val active = codec ?: return
        runCatching {
            queueInternalLocked(active, data, presentationTimeUs, flags)
        }.onFailure {
            releaseCodecOnly()
        }
    }

    private fun queueInternalLocked(
        decoder: MediaCodec,
        data: ByteArray,
        presentationTimeUs: Long,
        flags: Int,
    ) {
        val maxAttempts = 20
        for (attempt in 0 until maxAttempts) {
            if (drainFlag?.get() == false) return
            val inputIndex = decoder.dequeueInputBuffer(15_000L)
            if (inputIndex >= 0) {
                val buf = decoder.getInputBuffer(inputIndex) ?: return
                if (data.size > buf.capacity()) return
                buf.clear()
                buf.put(data)
                decoder.queueInputBuffer(inputIndex, 0, data.size, presentationTimeUs, flags)
                return
            }
        }
    }

    private fun releaseCodecOnly() {
        drainFlag?.set(false)
        drainFlag = null
        val t = drainThread
        drainThread = null
        runCatching {
            codec?.stop()
        }
        runCatching {
            t?.join(80L)
        }
        runCatching {
            codec?.release()
        }
        codec = null
    }

    @Synchronized
    fun release() {
        releaseCodecOnly()
        cachedSps = null
        cachedPps = null
        cachedIdr = null
        videoWidth = 0
        videoHeight = 0
    }
}
