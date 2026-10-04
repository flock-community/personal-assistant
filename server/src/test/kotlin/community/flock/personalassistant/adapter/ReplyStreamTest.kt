package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import io.kotest.assertions.nondeterministic.eventually
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.doubles.shouldBeGreaterThan
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.test.context.DynamicPropertyRegistry
import org.springframework.test.context.DynamicPropertySource
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.net.http.WebSocket
import java.net.http.WebSocketHandshakeException
import java.util.UUID
import java.util.concurrent.CompletionException
import java.util.concurrent.CompletionStage
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlin.time.Duration.Companion.seconds

/** docs/spec/streaming.md: the reply reaches the client over the ReplyStream socket while the model writes it. */
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class ReplyStreamTest : FunSpec() {
    @Value("\${local.server.port}")
    private var port: Int = 0

    private val http = HttpClient.newHttpClient()
    private val json = JsonMapper.builder().build()

    init {
        extensions(SpringExtension())
        afterSpec { model.stop(0) }

        test("each piece the model streams reaches the client, then the stored reply with the model's token counts") {
            val sessionId = openSession()
            val events = connect(sessionId)

            send(sessionId, "hello")

            val received = eventually(5.seconds) { events.toList().also { it.last()["kind"].asString() shouldBe "DONE" } }
            received.map { it["kind"].asString() to it["text"].asString() } shouldContainExactly
                listOf("DELTA" to "stub", "DELTA" to " reply", "DONE" to "stub reply")
            val done = received.last()
            done["sessionId"].asString() shouldBe sessionId
            done["answers"].size() shouldBe 1
            done["stats"]["promptTokens"].asInt() shouldBe 321
            done["stats"]["completionTokens"].asInt() shouldBe 2
            done["stats"]["window"].asInt() shouldBe 16000
            done["stats"]["tokensPerSecond"].asDouble() shouldBeGreaterThan 0.0
            // The stream is a view: the stored reply is the same text.
            getSession(sessionId)["messages"].values().last()["text"].asString() shouldBe "stub reply"
        }

        test("a client that connects mid-reply gets the reply so far, then the rest") {
            val sessionId = openSession()
            val firstPieceSent = CountDownLatch(1)
            val release = CountDownLatch(1)
            gate = firstPieceSent to release
            try {
                send(sessionId, "slow")
                firstPieceSent.await(5, TimeUnit.SECONDS) shouldBe true

                val events = connect(sessionId)
                eventually(5.seconds) { events.size shouldBe 1 }
                release.countDown()

                val received = eventually(5.seconds) { events.toList().also { it.last()["kind"].asString() shouldBe "DONE" } }
                received.map { it["kind"].asString() to it["text"].asString() } shouldContainExactly
                    listOf("SNAPSHOT" to "stub", "DELTA" to " reply", "DONE" to "stub reply")
            } finally {
                release.countDown()
                gate = null
            }
        }

        test("a stream the model server cuts off is a failed reply: the client is told, and nothing is stored") {
            val sessionId = openSession()
            val events = connect(sessionId)
            cutOff = true
            try {
                send(sessionId, "cut")

                val received = eventually(5.seconds) { events.toList().also { it.last()["kind"].asString() shouldBe "FAILED" } }
                received.map { it["kind"].asString() } shouldContainExactly listOf("DELTA", "FAILED")
                getSession(sessionId)["messages"].values().map { it["role"].asString() } shouldContainExactly listOf("USER")
            } finally {
                cutOff = false
            }
        }

        test("a page from another origin cannot open the stream") {
            val error =
                runCatching {
                    http.newWebSocketBuilder().header("Origin", "https://elsewhere.example")
                        .buildAsync(URI("ws://localhost:$port/sessions/${openSession()}/stream"), object : WebSocket.Listener {})
                        .join()
                }.exceptionOrNull()

            ((error as CompletionException).cause as WebSocketHandshakeException).response.statusCode() shouldBe 403
        }
    }

    private fun connect(sessionId: String): MutableList<JsonNode> {
        val events = CopyOnWriteArrayList<JsonNode>()
        http.newWebSocketBuilder().header("Origin", "http://localhost:5173")
            .buildAsync(
                URI("ws://localhost:$port/sessions/$sessionId/stream"),
                object : WebSocket.Listener {
                    private val text = StringBuilder()

                    override fun onText(socket: WebSocket, data: CharSequence, last: Boolean): CompletionStage<*>? {
                        text.append(data)
                        if (last) events.add(json.readTree(text.toString())).also { text.clear() }
                        socket.request(1)
                        return null
                    }
                },
            ).join()
        return events
    }

    private fun openSession(): String =
        json.readTree(request("/sessions", """{"onboarding":false}""").body())["sessionId"].asString()

    private fun send(sessionId: String, text: String) {
        val message = """{"role":"USER","messageId":"${UUID.randomUUID()}","authoredAt":"2026-09-25T06:00:00Z","text":"$text"}"""
        request("/messages", """{"sessionId":"$sessionId","clientGroupRef":null,"messages":[$message]}""").statusCode() shouldBe 200
    }

    private fun getSession(id: String): JsonNode =
        json.readTree(http.send(HttpRequest.newBuilder(URI("http://localhost:$port/sessions/$id")).build(), HttpResponse.BodyHandlers.ofString()).body())

    private fun request(path: String, body: String): HttpResponse<String> =
        http.send(
            HttpRequest.newBuilder(URI("http://localhost:$port$path")).header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body)).build(),
            HttpResponse.BodyHandlers.ofString(),
        )

    companion object {
        private const val NO_FACTS = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"""

        // Set by a test that connects mid-reply: the first latch opens after the first piece, the stub waits on the second.
        // Set by a test whose stream ends after the first piece, without a finish.
        @Volatile
        private var cutOff = false

        @Volatile
        private var gate: Pair<CountDownLatch, CountDownLatch>? = null

        // Streams "stub", " reply" and the usage event as llama-server and oMLX do; an Extraction gets one JSON body.
        private val model =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/embeddings") { exchange ->
                    exchange.sendResponseHeaders(503, -1)
                    exchange.close()
                }
                createContext("/v1/chat/completions") { exchange ->
                    val request = JsonMapper.builder().build().readTree(exchange.requestBody)
                    if (!request.path("stream").asBoolean(false)) {
                        val reply = """{"choices":[{"message":{"role":"assistant","content":${JsonMapper.builder().build().writeValueAsString(NO_FACTS)}}}]}""".toByteArray()
                        exchange.responseHeaders.add("Content-Type", "application/json")
                        exchange.sendResponseHeaders(200, reply.size.toLong())
                        exchange.responseBody.use { it.write(reply) }
                        return@createContext
                    }
                    exchange.responseHeaders.add("Content-Type", "text/event-stream")
                    exchange.sendResponseHeaders(200, 0)
                    exchange.responseBody.use { out ->
                        fun event(data: String) {
                            out.write("data: $data\n\n".toByteArray())
                            out.flush()
                        }
                        event("""{"choices":[{"index":0,"delta":{"role":"assistant","content":"stub"}}]}""")
                        if (cutOff) return@use
                        gate?.let { (sent, release) ->
                            sent.countDown()
                            release.await(5, TimeUnit.SECONDS)
                        }
                        Thread.sleep(20)
                        event("""{"choices":[{"index":0,"delta":{"content":" reply"}}]}""")
                        event("""{"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}""")
                        event("""{"choices":[],"usage":{"prompt_tokens":321,"completion_tokens":2,"total_tokens":323}}""")
                        event("[DONE]")
                    }
                }
                executor = Executors.newVirtualThreadPerTaskExecutor()
                start()
            }

        @JvmStatic
        @DynamicPropertySource
        fun properties(registry: DynamicPropertyRegistry) {
            registry.add("omlx.base-url") { "http://127.0.0.1:${model.address.port}" }
            registry.add("omlx.model") { "test-model" }
        }
    }
}
