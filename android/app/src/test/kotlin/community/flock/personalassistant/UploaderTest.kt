package community.flock.personalassistant

import com.sun.net.httpserver.HttpServer
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.net.InetSocketAddress
import java.time.Instant
import java.util.UUID

class UploaderTest {
    @get:Rule
    val folder = TemporaryFolder()

    private class Request(val path: String, val headers: Map<String, String>, val body: ByteArray)

    private val requests = mutableListOf<Request>()
    private var status = 200
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
        createContext("/") { exchange ->
            val headers = exchange.requestHeaders.mapValues { it.value.first() }.mapKeys { it.key.lowercase() }
            requests += Request(exchange.requestURI.path, headers, exchange.requestBody.readBytes())
            exchange.sendResponseHeaders(status, -1)
            exchange.close()
        }
        start()
    }
    private val address get() = "http://127.0.0.1:${server.address.port}"

    private fun note(audio: ByteArray = byteArrayOf(1, 2, 3)): VoiceNote {
        val file = folder.newFile().apply { writeBytes(audio) }
        return VoiceNote(UUID.fromString("0120e451-e735-4902-af59-5721e1c280a4"), Instant.parse("2026-11-11T09:00:00Z"), file)
    }

    @After
    fun stop() = server.stop(0)

    @Test
    fun `a voice note is posted as a wav body with its capture id and capture time`() {
        val audio = ByteArray(200_000) { it.toByte() }

        val sent = Uploader(address).send(note(audio))

        assertEquals(Sent.ACKNOWLEDGED, sent)
        val request = requests.single()
        assertEquals("/voice-notes", request.path)
        assertEquals("audio/wav", request.headers["content-type"])
        assertEquals("0120e451-e735-4902-af59-5721e1c280a4", request.headers["voice-note-id"])
        assertEquals("2026-11-11T09:00:00Z", request.headers["voice-note-authored-at"])
        assertArrayEquals(audio, request.body)
    }

    @Test
    fun `a voice note the backend cannot read is refused`() {
        for (code in listOf(400, 413, 422)) {
            status = code
            assertEquals(Sent.REFUSED, Uploader(address).send(note()))
        }
    }

    @Test
    fun `a backend that cannot take the voice note now gets it later`() {
        for (code in listOf(503, 502, 500)) {
            status = code
            assertEquals(Sent.LATER, Uploader(address).send(note()))
        }
    }

    @Test
    fun `a backend that is not there is unreachable`() {
        for (code in listOf(404, 302)) {
            status = code
            assertEquals(Sent.UNREACHABLE, Uploader(address).send(note()))
        }
        server.stop(0)
        assertEquals(Sent.UNREACHABLE, Uploader(address).send(note()))
        assertEquals(Sent.UNREACHABLE, Uploader("https://laptop.invalid").send(note()))
    }

    @Test
    fun `the address is an https origin, with http for a debug build only`() {
        assertEquals("https://laptop.tail1234.ts.net", Uploader.normalise(" https://laptop.tail1234.ts.net/ "))
        assertNull(Uploader.normalise("http://laptop.tail1234.ts.net"))
        assertEquals("http://10.0.2.2:8090", Uploader.normalise("http://10.0.2.2:8090", allowHttp = true))
        assertNull(Uploader.normalise("laptop.tail1234.ts.net"))
        assertNull(Uploader.normalise(""))
        assertNull(Uploader.normalise("https://"))
    }
}
