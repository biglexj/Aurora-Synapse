package com.biglexj.synapse.monitor

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream

class ClipboardAndWebcamTest {
    @Test
    fun encodesAndDecodesClipboardSyncFramesAndNormalizesDigest() {
        val hello = ClipboardSyncProtocol.encodeHello()
        assertEquals(8, hello.size)
        assertEquals("SYNC", String(hello, 0, 4, Charsets.US_ASCII))
        assertEquals(1, ((hello[4].toInt() and 0xFF) shl 8) or (hello[5].toInt() and 0xFF))

        val textPayload = "Hola Synapse\nLínea 2".toByteArray(Charsets.UTF_8)
        val encodedText = ClipboardSyncProtocol.encodeMessage(ClipboardSyncProtocol.KIND_TEXT, textPayload)
        val decodedText = ClipboardSyncProtocol.readMessage(ByteArrayInputStream(encodedText))
        assertEquals(ClipboardSyncProtocol.KIND_TEXT, decodedText?.kind)
        assertArrayEquals(textPayload, decodedText?.payload)

        val fakePng = byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x01, 0x02)
        val encodedImg = ClipboardSyncProtocol.encodeMessage(ClipboardSyncProtocol.KIND_IMAGE, fakePng)
        val decodedImg = ClipboardSyncProtocol.readMessage(ByteArrayInputStream(encodedImg))
        assertEquals(ClipboardSyncProtocol.KIND_IMAGE, decodedImg?.kind)
        assertArrayEquals(fakePng, decodedImg?.payload)

        val hb = ClipboardSyncProtocol.encodeMessage(ClipboardSyncProtocol.KIND_HEARTBEAT, ByteArray(0))
        val decodedHb = ClipboardSyncProtocol.readMessage(ByteArrayInputStream(hb))
        assertEquals(ClipboardSyncProtocol.KIND_HEARTBEAT, decodedHb?.kind)
        assertEquals(0, decodedHb?.payload?.size)

        // CRLF de Windows y LF de Android producen el mismo hash para evitar ecos.
        val crlfDigest = ClipboardSyncProtocol.computeDigest(
            ClipboardSyncProtocol.KIND_TEXT,
            "A\r\nB".toByteArray(Charsets.UTF_8),
        )
        val lfDigest = ClipboardSyncProtocol.computeDigest(
            ClipboardSyncProtocol.KIND_TEXT,
            "A\nB".toByteArray(Charsets.UTF_8),
        )
        assertEquals(crlfDigest, lfDigest)
        assertNotEquals(
            lfDigest,
            ClipboardSyncProtocol.computeDigest(ClipboardSyncProtocol.KIND_IMAGE, "A\nB".toByteArray(Charsets.UTF_8)),
        )
        assertNull(ClipboardSyncProtocol.readMessage(ByteArrayInputStream(ByteArray(0))))
    }

    @Test(expected = IllegalArgumentException::class)
    fun rejectsOversizedClipboardTextPayload() {
        val oversized = ByteArray(ClipboardSyncProtocol.MAX_TEXT_BYTES + 1)
        ClipboardSyncProtocol.encodeMessage(ClipboardSyncProtocol.KIND_TEXT, oversized)
    }

    @Test
    fun preventsClipboardEchoLoopsAcrossRemoteAndLocalChanges() {
        val filter = ClipboardEchoFilter(suppressWindowMs = 1_500L)
        val digestPc = ClipboardSyncProtocol.computeDigest(
            ClipboardSyncProtocol.KIND_TEXT,
            "copiado en Windows".toByteArray(Charsets.UTF_8),
        )
        val digestPhone = ClipboardSyncProtocol.computeDigest(
            ClipboardSyncProtocol.KIND_TEXT,
            "copiado en Android".toByteArray(Charsets.UTF_8),
        )

        assertTrue(filter.shouldApplyRemote(digestPc))
        filter.recordRemoteApplied(digestPc, nowMs = 1_000L)
        // Eco inmediato del portapapeles local tras aplicar lo que llegó del PC: bloqueado.
        assertFalse(filter.shouldSendLocal(digestPc, nowMs = 1_200L))
        assertFalse(filter.shouldSendLocal(digestPc, nowMs = 5_000L))
        // Mismo contenido llegando otra vez del PC: ignorado.
        assertFalse(filter.shouldApplyRemote(digestPc))

        // Nuevo texto copiado en el teléfono: sí se envía, pero solo una vez.
        assertTrue(filter.shouldSendLocal(digestPhone, nowMs = 5_500L))
        assertFalse(filter.shouldSendLocal(digestPhone, nowMs = 5_600L))
        assertFalse(filter.shouldApplyRemote(digestPhone))
    }

    @Test
    fun encodesWebcamHelloFrameHeaderAndConvertsYuv420ToNv21() {
        val hello = WebcamStreamProtocol.encodeHello(
            codec = WebcamStreamProtocol.CODEC_MJPEG,
            facing = WebcamStreamProtocol.FACING_FRONT,
            width = 1280,
            height = 720,
            fps = 30,
        )
        assertEquals(12, hello.size)
        assertEquals("SYNV", String(hello, 0, 4, Charsets.US_ASCII))
        assertEquals(WebcamStreamProtocol.CODEC_MJPEG, hello[4])
        assertEquals(WebcamStreamProtocol.FACING_FRONT, hello[5])
        assertEquals(1280, ((hello[6].toInt() and 0xFF) shl 8) or (hello[7].toInt() and 0xFF))
        assertEquals(720, ((hello[8].toInt() and 0xFF) shl 8) or (hello[9].toInt() and 0xFF))
        assertEquals(30, ((hello[10].toInt() and 0xFF) shl 8) or (hello[11].toInt() and 0xFF))

        val hdr = WebcamStreamProtocol.encodeFrameHeader(
            payloadLen = 24_576,
            rotationDeg = 90,
            flags = WebcamStreamProtocol.FLAG_MIRROR or WebcamStreamProtocol.FLAG_KEYFRAME,
        )
        assertEquals(8, hdr.size)
        val parsedLen = ((hdr[0].toInt() and 0xFF) shl 24) or
            ((hdr[1].toInt() and 0xFF) shl 16) or
            ((hdr[2].toInt() and 0xFF) shl 8) or
            (hdr[3].toInt() and 0xFF)
        assertEquals(24_576, parsedLen)
        assertEquals(90, ((hdr[4].toInt() and 0xFF) shl 8) or (hdr[5].toInt() and 0xFF))
        assertEquals(3, ((hdr[6].toInt() and 0xFF) shl 8) or (hdr[7].toInt() and 0xFF))

        val picked = WebcamStreamProtocol.selectBestSize(
            supported = listOf(640 to 480, 1280 to 720, 1920 to 1080, 3840 to 2160),
            targetWidth = 3840,
            targetHeight = 2160,
        )
        assertEquals(3840 to 2160, picked)

        // Rotación dinámica: cámara trasera (sensor 90°) y frontal (sensor 270°)
        assertEquals(90, WebcamStreamProtocol.computeFrameRotation(90, 0, frontFacing = false))
        assertEquals(0, WebcamStreamProtocol.computeFrameRotation(90, 270, frontFacing = false))
        assertEquals(180, WebcamStreamProtocol.computeFrameRotation(90, 90, frontFacing = false))
        assertEquals(270, WebcamStreamProtocol.computeFrameRotation(270, 0, frontFacing = true))
        assertEquals(0, WebcamStreamProtocol.computeFrameRotation(270, 270, frontFacing = true))
        assertEquals(180, WebcamStreamProtocol.computeFrameRotation(270, 90, frontFacing = true))

        // 2x2 YUV420 con padding en rowStride -> NV21 (4 bytes Y + V, U).
        val y = byteArrayOf(10, 20, 99, 99, 30, 40, 99, 99)
        val u = byteArrayOf(110)
        val v = byteArrayOf(220.toByte())
        val nv21 = WebcamStreamProtocol.yuv420PlanesToNv21(
            width = 2,
            height = 2,
            yBytes = y,
            yRowStride = 4,
            uBytes = u,
            vBytes = v,
            uvRowStride = 1,
            uvPixelStride = 1,
        )
        assertArrayEquals(byteArrayOf(10, 20, 30, 40, 220.toByte(), 110), nv21)
    }
}
