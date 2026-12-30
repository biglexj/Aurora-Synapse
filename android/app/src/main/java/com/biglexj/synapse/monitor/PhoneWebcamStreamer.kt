package com.biglexj.synapse.monitor

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.graphics.Rect
import android.graphics.YuvImage
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.util.Range
import android.view.OrientationEventListener
import android.view.Surface
import android.view.WindowManager
import com.biglexj.synapse.core.ConnectionErrorFormatter
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.nio.ByteBuffer
import kotlin.math.abs

/**
 * Protocolo binario del subcanal `SYNV` (puerto 49297) para transmitir la cámara del teléfono
 * como cámara web del PC.
 */
object WebcamStreamProtocol {
    const val MAGIC = "SYNV"
    const val CODEC_MJPEG: Byte = 1
    const val CODEC_H264: Byte = 2

    const val FACING_BACK: Byte = 0
    const val FACING_FRONT: Byte = 1

    const val FLAG_MIRROR = 0x01
    const val FLAG_KEYFRAME = 0x02

    const val HEADER_SIZE = 12
    const val FRAME_HEADER_SIZE = 8
    const val MAX_FRAME_BYTES = 8 * 1024 * 1024

    /**
     * Calcula la rotación de fotograma Camera2 (0/90/180/270) combinando la orientación física
     * del sensor con la rotación real del teléfono para que vertical salga vertical y al girar
     * a horizontal gire automáticamente en PC.
     */
    fun computeFrameRotation(
        sensorOrientation: Int,
        deviceOrientationDeg: Int,
        frontFacing: Boolean,
    ): Int {
        val device = ((deviceOrientationDeg + 45) / 90 * 90) % 360
        return if (frontFacing) {
            (sensorOrientation - device + 360) % 360
        } else {
            (sensorOrientation + device) % 360
        }
    }

    fun encodeHello(
        codec: Byte = CODEC_MJPEG,
        facing: Byte = FACING_BACK,
        width: Int,
        height: Int,
        fps: Int = 30,
    ): ByteArray {
        val w = width.coerceIn(160, 4096)
        val h = height.coerceIn(120, 3072)
        val f = fps.coerceIn(10, 60)
        return byteArrayOf(
            'S'.code.toByte(),
            'Y'.code.toByte(),
            'N'.code.toByte(),
            'V'.code.toByte(),
            codec,
            facing,
            ((w ushr 8) and 0xFF).toByte(),
            (w and 0xFF).toByte(),
            ((h ushr 8) and 0xFF).toByte(),
            (h and 0xFF).toByte(),
            ((f ushr 8) and 0xFF).toByte(),
            (f and 0xFF).toByte(),
        )
    }

    fun encodeFrameHeader(payloadLen: Int, rotationDeg: Int, flags: Int): ByteArray {
        require(payloadLen in 0..MAX_FRAME_BYTES) { "Fotograma fuera de rango: $payloadLen" }
        val rot = ((rotationDeg % 360) + 360) % 360
        return byteArrayOf(
            ((payloadLen ushr 24) and 0xFF).toByte(),
            ((payloadLen ushr 16) and 0xFF).toByte(),
            ((payloadLen ushr 8) and 0xFF).toByte(),
            (payloadLen and 0xFF).toByte(),
            ((rot ushr 8) and 0xFF).toByte(),
            (rot and 0xFF).toByte(),
            ((flags ushr 8) and 0xFF).toByte(),
            (flags and 0xFF).toByte(),
        )
    }

    /**
     * Elige la resolución más cercana a `(targetWidth, targetHeight)` respetando relación de aspecto
     * y evitando tamaños superiores innecesarios.
     */
    fun selectBestSize(
        supported: List<Pair<Int, Int>>,
        targetWidth: Int,
        targetHeight: Int,
    ): Pair<Int, Int> {
        if (supported.isEmpty()) return targetWidth to targetHeight
        supported.firstOrNull { it.first == targetWidth && it.second == targetHeight }?.let { return it }
        val targetAspect = targetWidth.toDouble() / targetHeight.coerceAtLeast(1).toDouble()
        return supported.minWith(
            compareBy<Pair<Int, Int>>(
                { (abs((it.first.toDouble() / it.second.coerceAtLeast(1).toDouble()) - targetAspect) * 100.0).toInt() },
                { abs(it.first - targetWidth) + abs(it.second - targetHeight) },
            ),
        )
    }

    /**
     * Convierte los planos Y, U, V de `YUV_420_888` a búfer contiguo NV21 (Y + VU intercalado)
     * compatible con `YuvImage.compressToJpeg`.
     */
    fun yuv420PlanesToNv21(
        width: Int,
        height: Int,
        yBytes: ByteArray,
        yRowStride: Int,
        uBytes: ByteArray,
        vBytes: ByteArray,
        uvRowStride: Int,
        uvPixelStride: Int,
        outNv21: ByteArray = ByteArray(width * height * 3 / 2),
    ): ByteArray {
        val ySize = width * height
        var dst = 0
        if (yRowStride == width) {
            System.arraycopy(yBytes, 0, outNv21, 0, minOf(ySize, yBytes.size))
            dst = ySize
        } else {
            for (row in 0 until height) {
                val srcRow = row * yRowStride
                val copyLen = minOf(width, yBytes.size - srcRow).coerceAtLeast(0)
                if (copyLen > 0) {
                    System.arraycopy(yBytes, srcRow, outNv21, dst, copyLen)
                }
                dst += width
            }
        }

        val chromaHeight = height / 2
        val chromaWidth = width / 2
        if (uvPixelStride == 2) {
            // Ruta rápida para 1080p/4K: evita bucles innecesarios cuando los planos UV tienen paso 2.
            val pairsLimit = minOf(vBytes.size, uBytes.size)
            for (row in 0 until chromaHeight) {
                var idx = row * uvRowStride
                val endDst = dst + chromaWidth * 2
                while (dst + 1 < endDst && idx < pairsLimit) {
                    outNv21[dst] = vBytes[idx]
                    outNv21[dst + 1] = uBytes[idx]
                    idx += 2
                    dst += 2
                }
                while (dst + 1 < endDst && dst + 1 < outNv21.size) {
                    outNv21[dst] = 128.toByte()
                    outNv21[dst + 1] = 128.toByte()
                    dst += 2
                }
            }
        } else {
            for (row in 0 until chromaHeight) {
                val rowStart = row * uvRowStride
                for (col in 0 until chromaWidth) {
                    val idx = rowStart + col * uvPixelStride
                    val vVal = if (idx < vBytes.size) vBytes[idx] else 128.toByte()
                    val uVal = if (idx < uBytes.size) uBytes[idx] else 128.toByte()
                    if (dst + 1 < outNv21.size) {
                        outNv21[dst] = vVal
                        outNv21[dst + 1] = uVal
                        dst += 2
                    }
                }
            }
        }
        return outNv21
    }
}

private data class EncodedCameraFrame(
    val jpeg: ByteArray,
    val rotationDeg: Int,
    val flags: Int,
)

/**
 * Captura la cámara del teléfono mediante Camera2 (`YUV_420_888` → MJPEG, 720p/1080p a 30 fps)
 * y la transmite en tiempo real a Synapse PC (`SYNV` en TCP 49297).
 */
class PhoneWebcamStreamer {
    @Volatile
    private var activeSocket: Socket? = null

    @Volatile
    private var activeCamera: CameraDevice? = null

    @Volatile
    private var activeSession: CameraCaptureSession? = null

    @Volatile
    private var activeReader: ImageReader? = null

    @Volatile
    private var previewSurface: Surface? = null

    fun setPreviewSurface(surface: Surface?) {
        previewSurface = surface
    }

    fun stop() {
        runCatching { activeSession?.close() }
        runCatching { activeCamera?.close() }
        runCatching { activeReader?.close() }
        runCatching { activeSocket?.close() }
        activeSession = null
        activeCamera = null
        activeReader = null
        activeSocket = null
    }

    @SuppressLint("MissingPermission")
    suspend fun stream(
        context: Context,
        host: String,
        port: Int = SCREEN_STREAM_PORT,
        frontFacing: Boolean,
        targetWidth: Int,
        targetHeight: Int,
        targetFps: Int = 30,
        onConnected: (width: Int, height: Int, front: Boolean) -> Unit,
        onFpsUpdate: (Int) -> Unit,
        onError: (String) -> Unit,
    ) = withContext(Dispatchers.IO) {
        val manager = context.getSystemService(Context.CAMERA_SERVICE) as? CameraManager
        if (manager == null) {
            onError("Este dispositivo no dispone de servicio de cámara.")
            return@withContext
        }

        val desiredLens = if (frontFacing) {
            CameraCharacteristics.LENS_FACING_FRONT
        } else {
            CameraCharacteristics.LENS_FACING_BACK
        }
        val cameraId = selectCameraId(manager, desiredLens)
        if (cameraId == null) {
            onError("No se encontró ninguna cámara disponible en el teléfono.")
            return@withContext
        }

        val chars = manager.getCameraCharacteristics(cameraId)
        val actualFront = chars.get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_FRONT
        val sensorOrientation = chars.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
        val map = chars.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
        val supportedSizes = map?.getOutputSizes(ImageFormat.YUV_420_888)
            ?.map { it.width to it.height }
            .orEmpty()
        val (chosenW, chosenH) = WebcamStreamProtocol.selectBestSize(
            supported = supportedSizes,
            targetWidth = targetWidth,
            targetHeight = targetHeight,
        )

        val socket = Socket()
        activeSocket = socket
        val cameraThread = HandlerThread("SynapseWebcam").apply { start() }
        val cameraHandler = Handler(cameraThread.looper)
        val frameChannel = Channel<EncodedCameraFrame>(capacity = Channel.CONFLATED)

        // Detectar orientación física del teléfono en tiempo real (vertical / horizontal)
        // incluso si el giro automático del sistema está bloqueado.
        var deviceOrientationDeg = initialDisplayOrientationDeg(context)
        val orientationListener = object : OrientationEventListener(context.applicationContext) {
            override fun onOrientationChanged(orientation: Int) {
                if (orientation == ORIENTATION_UNKNOWN) return
                val snapped = ((orientation + 45) / 90 * 90) % 360
                // Histéresis de ±25° alrededor de cada cardinal para evitar parpadeos al inclinar.
                val delta = abs(orientation - snapped).let { d -> minOf(d, 360 - d) }
                if (delta <= 25 && snapped != deviceOrientationDeg) {
                    deviceOrientationDeg = snapped
                }
            }
        }
        withContext(Dispatchers.Main) {
            if (orientationListener.canDetectOrientation()) {
                orientationListener.enable()
            }
        }

        try {
            socket.tcpNoDelay = true
            socket.sendBufferSize = 1024 * 1024
            socket.soTimeout = 4_000
            socket.connect(InetSocketAddress(host, port), 4_000)

            val output = socket.getOutputStream()
            val input = socket.getInputStream()
            val facingByte = if (actualFront) WebcamStreamProtocol.FACING_FRONT else WebcamStreamProtocol.FACING_BACK
            output.write(
                WebcamStreamProtocol.encodeHello(
                    codec = WebcamStreamProtocol.CODEC_MJPEG,
                    facing = facingByte,
                    width = chosenW,
                    height = chosenH,
                    fps = targetFps,
                ),
            )
            output.flush()

            val ack = input.read()
            if (ack != 1) {
                onError("Synapse PC no aceptó la conexión de cámara web.")
                return@withContext
            }
            socket.soTimeout = 0

            val reader = ImageReader.newInstance(chosenW, chosenH, ImageFormat.YUV_420_888, 2)
            activeReader = reader

            val jpegQuality = if (chosenW >= 3000) 68 else 72
            val nv21Scratch = ByteArray(chosenW * chosenH * 3 / 2)
            var yScratch = ByteArray(chosenW * chosenH)
            var uScratch = ByteArray(chosenW * chosenH / 2)
            var vScratch = ByteArray(chosenW * chosenH / 2)
            val jpegStream = ByteArrayOutputStream(if (chosenW >= 3000) 192 * 1024 else 72 * 1024)
            val flags = WebcamStreamProtocol.FLAG_KEYFRAME or if (actualFront) WebcamStreamProtocol.FLAG_MIRROR else 0
            val minFrameIntervalNs = 1_000_000_000L / targetFps.coerceIn(15, 30)
            var lastEncodedNs = 0L

            reader.setOnImageAvailableListener({ ir ->
                val img = runCatching { ir.acquireLatestImage() }.getOrNull() ?: return@setOnImageAvailableListener
                try {
                    val now = System.nanoTime()
                    if (now - lastEncodedNs < minFrameIntervalNs * 8 / 10) {
                        return@setOnImageAvailableListener
                    }
                    lastEncodedNs = now
                    val planes = img.planes
                    if (planes.size >= 3) {
                        yScratch = readBufferInto(planes[0].buffer, yScratch)
                        uScratch = readBufferInto(planes[1].buffer, uScratch)
                        vScratch = readBufferInto(planes[2].buffer, vScratch)
                        val jpeg = encodePlanesToJpeg(
                            width = img.width,
                            height = img.height,
                            yBytes = yScratch,
                            yRowStride = planes[0].rowStride,
                            uBytes = uScratch,
                            vBytes = vScratch,
                            uvRowStride = planes[1].rowStride,
                            uvPixelStride = planes[1].pixelStride,
                            nv21Scratch = nv21Scratch,
                            jpegOut = jpegStream,
                            quality = jpegQuality,
                        )
                        if (jpeg != null && jpeg.size <= WebcamStreamProtocol.MAX_FRAME_BYTES) {
                            val dynamicRot = WebcamStreamProtocol.computeFrameRotation(
                                sensorOrientation = sensorOrientation,
                                deviceOrientationDeg = deviceOrientationDeg,
                                frontFacing = actualFront,
                            )
                            frameChannel.trySend(EncodedCameraFrame(jpeg, dynamicRot, flags))
                        }
                    }
                } finally {
                    runCatching { img.close() }
                }
            }, cameraHandler)

            val cameraDeferred = CompletableDeferred<CameraDevice>()
            val disconnectedDeferred = CompletableDeferred<Unit>()
            manager.openCamera(
                cameraId,
                object : CameraDevice.StateCallback() {
                    override fun onOpened(camera: CameraDevice) {
                        activeCamera = camera
                        cameraDeferred.complete(camera)
                    }

                    override fun onDisconnected(camera: CameraDevice) {
                        runCatching { camera.close() }
                        disconnectedDeferred.complete(Unit)
                    }

                    override fun onError(camera: CameraDevice, error: Int) {
                        runCatching { camera.close() }
                        cameraDeferred.completeExceptionally(
                            IllegalStateException("La cámara del dispositivo devolvió error $error."),
                        )
                        disconnectedDeferred.complete(Unit)
                    }
                },
                cameraHandler,
            )

            val camera = cameraDeferred.await()
            val targets = buildList {
                add(reader.surface)
                previewSurface?.takeIf { it.isValid }?.let { add(it) }
            }

            val sessionDeferred = CompletableDeferred<CameraCaptureSession>()
            @Suppress("DEPRECATION")
            camera.createCaptureSession(
                targets,
                object : CameraCaptureSession.StateCallback() {
                    override fun onConfigured(session: CameraCaptureSession) {
                        activeSession = session
                        sessionDeferred.complete(session)
                    }

                    override fun onConfigureFailed(session: CameraCaptureSession) {
                        sessionDeferred.completeExceptionally(
                            IllegalStateException("No se pudo configurar la sesión de cámara."),
                        )
                    }
                },
                cameraHandler,
            )

            val session = sessionDeferred.await()
            val requestBuilder = camera.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply {
                targets.forEach { addTarget(it) }
                set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
                set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, Range(15, targetFps.coerceIn(15, 30)))
            }
            session.setRepeatingRequest(requestBuilder.build(), null, cameraHandler)

            onConnected(chosenW, chosenH, actualFront)

            coroutineScope {
                val disconnectMonitor = launch {
                    disconnectedDeferred.await()
                    frameChannel.close()
                }
                try {
                    var framesInSec = 0
                    var fpsWindowStart = System.currentTimeMillis()
                    for (frame in frameChannel) {
                        if (!currentCoroutineContext().isActive) break
                        val header = WebcamStreamProtocol.encodeFrameHeader(
                            payloadLen = frame.jpeg.size,
                            rotationDeg = frame.rotationDeg,
                            flags = frame.flags,
                        )
                        output.write(header)
                        output.write(frame.jpeg)
                        output.flush()
                        framesInSec += 1
                        val nowMs = System.currentTimeMillis()
                        if (nowMs - fpsWindowStart >= 1000L) {
                            onFpsUpdate(framesInSec)
                            framesInSec = 0
                            fpsWindowStart = nowMs
                        }
                    }
                } finally {
                    disconnectMonitor.cancel()
                }
            }
        } catch (e: Exception) {
            if (currentCoroutineContext().isActive) {
                onError(
                    ConnectionErrorFormatter.format(
                        e,
                        "Se detuvo la transmisión de la cámara web hacia el PC.",
                    ),
                )
            }
        } finally {
            runCatching { orientationListener.disable() }
            frameChannel.close()
            onFpsUpdate(0)
            stop()
            runCatching { cameraThread.quitSafely() }
        }
    }

    @Suppress("DEPRECATION")
    private fun initialDisplayOrientationDeg(context: Context): Int {
        val wm = context.getSystemService(Context.WINDOW_SERVICE) as? WindowManager
        return when (wm?.defaultDisplay?.rotation) {
            Surface.ROTATION_90 -> 270
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 90
            else -> 0
        }
    }

    private fun selectCameraId(manager: CameraManager, desiredLens: Int): String? {
        val ids = runCatching { manager.cameraIdList }.getOrNull().orEmpty()
        for (id in ids) {
            val facing = runCatching {
                manager.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING)
            }.getOrNull()
            if (facing == desiredLens) return id
        }
        return ids.firstOrNull()
    }

    private fun encodePlanesToJpeg(
        width: Int,
        height: Int,
        yBytes: ByteArray,
        yRowStride: Int,
        uBytes: ByteArray,
        vBytes: ByteArray,
        uvRowStride: Int,
        uvPixelStride: Int,
        nv21Scratch: ByteArray,
        jpegOut: ByteArrayOutputStream,
        quality: Int,
    ): ByteArray? {
        WebcamStreamProtocol.yuv420PlanesToNv21(
            width = width,
            height = height,
            yBytes = yBytes,
            yRowStride = yRowStride,
            uBytes = uBytes,
            vBytes = vBytes,
            uvRowStride = uvRowStride,
            uvPixelStride = uvPixelStride,
            outNv21 = nv21Scratch,
        )
        jpegOut.reset()
        val yuv = YuvImage(nv21Scratch, ImageFormat.NV21, width, height, null)
        if (!yuv.compressToJpeg(Rect(0, 0, width, height), quality, jpegOut)) {
            return null
        }
        return jpegOut.toByteArray()
    }

    private fun readBufferInto(buffer: ByteBuffer, scratch: ByteArray): ByteArray {
        val dup = buffer.duplicate()
        dup.rewind()
        val needed = dup.remaining()
        val dst = if (scratch.size >= needed) scratch else ByteArray(needed)
        dup.get(dst, 0, needed)
        return dst
    }
}
