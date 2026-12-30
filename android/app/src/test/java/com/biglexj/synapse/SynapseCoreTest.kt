package com.biglexj.synapse

import com.biglexj.synapse.core.EcosystemCatalog
import com.biglexj.synapse.core.LanSubnetScanner
import com.biglexj.synapse.core.SynapseLanParser
import com.biglexj.synapse.core.UdpBeaconParser
import com.biglexj.synapse.monitor.AnnexBNalSplitter
import com.biglexj.synapse.monitor.StreamInputProtocol
import com.biglexj.synapse.monitor.StreamProtocol
import com.biglexj.synapse.ui.screens.FloatingDockMath
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SynapseCoreTest {
    @Test
    fun parsesValidPairingQrAndNormalizesAddress() {
        val ticket = "a".repeat(64)
        val qr = "aurora-synapse://pair?v=1&address=http%3A%2F%2F192.168.1.40%3A49295&ticket=$ticket"
        val result = SynapseLanParser.parsePairingQr(qr)
        assertTrue(result.isSuccess)
        val payload = result.getOrThrow()
        assertEquals("http://192.168.1.40:49295", payload.address)
        assertEquals(ticket, payload.ticket)
    }

    @Test
    fun rejectsInvalidPairingQr() {
        assertTrue(SynapseLanParser.parsePairingQr("https://example.com").isFailure)
        assertTrue(SynapseLanParser.parsePairingQr("aurora-synapse://pair?address=http://192.168.1.1:49295&ticket=short").isFailure)
    }

    @Test
    fun normalizesManualIpAddressWithDefaultPort() {
        assertEquals(
            "http://192.168.1.50:49295",
            SynapseLanParser.normalizeBaseUrl("192.168.1.50").getOrThrow(),
        )
        assertEquals(
            "http://10.0.0.12:49299",
            SynapseLanParser.normalizeBaseUrl("http://10.0.0.12:49299/").getOrThrow(),
        )
        assertTrue(SynapseLanParser.normalizeBaseUrl("   ").isFailure)
    }

    @Test
    fun classifiesCommonLinksAndExtensions() {
        assertEquals("luna", EcosystemCatalog.classifyIntent("https://youtu.be/dQw4w9WgXcQ")?.recommendedAppId)
        assertEquals("gallerydl", EcosystemCatalog.classifyIntent("https://www.pixiv.net/artworks/123")?.recommendedAppId)
        assertEquals("elytesia", EcosystemCatalog.classifyIntent("cancion.mid")?.recommendedAppId)
        assertEquals("prisma-upscaler", EcosystemCatalog.classifyIntent("foto.png")?.recommendedAppId)
        assertEquals("wintts", EcosystemCatalog.classifyIntent("notas.md")?.recommendedAppId)
        assertEquals(null, EcosystemCatalog.classifyIntent("   "))
    }

    @Test
    fun parsesStreamHeaderAndRejectsBadMagic() {
        val header = byteArrayOf(
            'S'.code.toByte(), 'Y'.code.toByte(), 'N'.code.toByte(), 'S'.code.toByte(),
            0x00, 0x01, 0x00, 0x00,
            0x00, 0x00, 0x05, 0x00, // 1280
            0x00, 0x00, 0x02, 0xD0.toByte(), // 720
        )
        val parsed = StreamProtocol.parseHeader(header).getOrThrow()
        assertEquals(1, parsed.version)
        assertEquals(1280, parsed.width)
        assertEquals(720, parsed.height)

        val bad = header.clone().apply { this[0] = 'X'.code.toByte() }
        assertTrue(StreamProtocol.parseHeader(bad).isFailure)
    }

    @Test
    fun splitsAnnexBNalUnitsAcrossChunks() {
        val splitter = AnnexBNalSplitter()
        val chunk1 = byteArrayOf(0, 0, 0, 1, 0x67, 0x42, 0, 0)
        val chunk2 = byteArrayOf(1, 0x68, 0xCE.toByte(), 0, 0, 0, 1, 0x65, 0x88.toByte())
        assertTrue(splitter.feed(chunk1).isEmpty())
        val units = splitter.feed(chunk2)
        assertEquals(2, units.size)
        assertEquals(7, AnnexBNalSplitter.nalType(units[0])) // SPS
        assertEquals(8, AnnexBNalSplitter.nalType(units[1])) // PPS
    }

    @Test
    fun parsesUdpBeaconAndReadsDynamicPort() {
        val raw = """{"device_id":"synapse_desktop_pc","device_name":"PC-BIGLEX","port":49295,"target_app":"synapse","capabilities":["dispatch","screen-stream"]}"""
        val pc = UdpBeaconParser.parseBeacon(raw, "192.168.1.99")
        assertNotNull(pc)
        assertEquals("PC-BIGLEX", pc!!.deviceName)
        assertEquals("http://192.168.1.99:49295", pc.baseUrl)
        assertTrue(pc.capabilities.contains("screen-stream"))
        assertNull(UdpBeaconParser.parseBeacon("{}", "192.168.1.99"))
    }

    @Test
    fun generatesSubnetCandidatesAndParsesLanStatus() {
        val candidates = LanSubnetScanner.subnetCandidates(
            localIp = "192.168.1.103",
            preferredHosts = listOf("http://192.168.1.121:49295"),
        )
        assertEquals(253, candidates.size)
        assertEquals("192.168.1.121", candidates.first())
        assertTrue(!candidates.contains("192.168.1.103"))

        val statusJson = """{"status":"online","app":"Synapse","pc_name":"PC-BIGLEX","version":"2.0.0","protocol":"synapse-v1"}"""
        val discovered = LanSubnetScanner.parseStatusResponse(statusJson, "192.168.1.121")
        assertNotNull(discovered)
        assertEquals("PC-BIGLEX", discovered!!.deviceName)
        assertEquals("http://192.168.1.121:49295", discovered.baseUrl)
        assertNull(LanSubnetScanner.parseStatusResponse("""{"status":"online","app":"Other"}""", "192.168.1.50"))
    }

    @Test
    fun encodesRemoteKeyboardAndTouchFrames() {
        val textFrame = StreamInputProtocol.encodeTextFrame("Hola")
        assertEquals('S'.code.toByte(), textFrame[0])
        assertEquals('I'.code.toByte(), textFrame[3])
        assertEquals(1.toByte(), textFrame[4])
        assertEquals(4, ((textFrame[5].toInt() and 0xFF) shl 8) or (textFrame[6].toInt() and 0xFF))

        val keyFrame = StreamInputProtocol.encodeKeyFrame(
            vk = StreamInputProtocol.VK_X,
            modifiers = StreamInputProtocol.MOD_CTRL,
        )
        assertEquals(8, keyFrame.size)
        assertEquals(2.toByte(), keyFrame[4])
        assertEquals(StreamInputProtocol.MOD_CTRL.toByte(), keyFrame[5])
        assertEquals(StreamInputProtocol.VK_X.toByte(), keyFrame[7])

        val clickFrame = StreamInputProtocol.encodeMouseClickFrame(1, 32768, 16384)
        assertEquals(10, clickFrame.size)
        assertEquals(3.toByte(), clickFrame[4])

        val hello = StreamProtocol.encodeClientHello(
            com.biglexj.synapse.monitor.PhoneDisplaySpec(2712, 1220, 120),
        )
        assertEquals(10, hello.size)
        assertEquals('H'.code.toByte(), hello[3])

        val d1 = StreamInputProtocol.computeTextDiff("Hola", "Hola mundo")
        assertEquals(0, d1.backspaces)
        assertEquals(" mundo", d1.insertion)

        val d2 = StreamInputProtocol.computeTextDiff("Holla", "Hola")
        assertEquals(2, d2.backspaces)
        assertEquals("a", d2.insertion)

        val d3 = StreamInputProtocol.computeTextDiff("Hola", "")
        assertEquals(4, d3.backspaces)
        assertEquals("", d3.insertion)

        val micHello = com.biglexj.synapse.monitor.AudioStreamProtocol.encodeHello("SYNM")
        assertEquals(12, micHello.size)
        assertEquals('M'.code.toByte(), micHello[3])
    }

    @Test
    fun docksFloatingToolsToLeftOrRightByFiftyPercentThreshold() {
        assertFalse(FloatingDockMath.shouldDockRight(centerX = 499f, containerWidth = 1000f))
        assertTrue(FloatingDockMath.shouldDockRight(centerX = 500f, containerWidth = 1000f))
        assertTrue(FloatingDockMath.shouldDockRight(centerX = 780f, containerWidth = 1000f))

        assertEquals(0f, FloatingDockMath.dockedHandleX(dockedRight = false, containerWidth = 1000f, handleWidth = 64f), 0.01f)
        assertEquals(936f, FloatingDockMath.dockedHandleX(dockedRight = true, containerWidth = 1000f, handleWidth = 64f), 0.01f)

        assertEquals(
            300f,
            FloatingDockMath.expandedToolbarX(
                dockedRight = true,
                centered = true,
                containerWidth = 1000f,
                toolbarWidth = 400f,
                marginPx = 20f,
            ),
            0.01f,
        )
        assertEquals(
            20f,
            FloatingDockMath.expandedToolbarX(
                dockedRight = false,
                centered = false,
                containerWidth = 1000f,
                toolbarWidth = 400f,
                marginPx = 20f,
            ),
            0.01f,
        )
        assertEquals(
            580f,
            FloatingDockMath.expandedToolbarX(
                dockedRight = true,
                centered = false,
                containerWidth = 1000f,
                toolbarWidth = 400f,
                marginPx = 20f,
            ),
            0.01f,
        )
        assertEquals(50f, FloatingDockMath.clampAxis(10f, 50f, 200f), 0.01f)
        assertEquals(200f, FloatingDockMath.clampAxis(250f, 50f, 200f), 0.01f)
    }
}
