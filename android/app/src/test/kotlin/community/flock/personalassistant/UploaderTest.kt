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
    private var answer = ""
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
        createContext("/") { exchange ->
            val headers = exchange.requestHeaders.mapValues { it.value.first() }.mapKeys { it.key.lowercase() }
            requests += Request(exchange.requestURI.path, headers, exchange.requestBody.readBytes())
            val body = answer.toByteArray()
            exchange.sendResponseHeaders(status, if (body.isEmpty()) -1 else body.size.toLong())
            if (body.isNotEmpty()) exchange.responseBody.write(body)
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

    @Test
    fun `an address whose host is not the one it reads as is no address`() {
        // The page's setAddress shows this in the app's dialog (MainActivity.setAddress): it reads as the user's laptop,
        // and the client, its bridge and every voice note would go to evil.example.
        assertNull(Uploader.normalise("https://laptop.tail1234.ts.net@evil.example"))
    }

    @Test
    fun `the session the backend stored a voice note in is told`() {
        val told = mutableListOf<String>()
        answer = """{"sessionId":"7f3c1c1e-0000-4000-8000-000000000001"}"""

        assertEquals(Sent.ACKNOWLEDGED, Uploader(address) { told += it }.send(note()))

        assertEquals(listOf("7f3c1c1e-0000-4000-8000-000000000001"), told)
    }

    @Test
    fun `a voice note in which nothing was said, or an answer that is no receipt, tells no session`() {
        val told = mutableListOf<String>()
        // The backend's answer for a silent note has "sessionId": null; Android's optString reads that as "null".
        val silent = """{"messageId":"7f3c1c1e-0000-4000-8000-000000000002","sessionId":null}"""
        for (body in listOf("", "{}", "not json", """{"sessionId":""}""", """{"sessionId":"<script>"}""", silent, """{"sessionId":42}""")) {
            answer = body
            assertEquals(body, Sent.ACKNOWLEDGED, Uploader(address) { told += it }.send(note()))
        }
        status = 503
        answer = """{"sessionId":"7f3c1c1e-0000-4000-8000-000000000001"}"""
        assertEquals(Sent.LATER, Uploader(address) { told += it }.send(note()))

        assertEquals(emptyList<String>(), told)
    }
}
