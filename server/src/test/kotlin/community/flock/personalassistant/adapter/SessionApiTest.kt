package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.adapter.outbound.inference.OmlxModelGateway
import community.flock.personalassistant.application.port.outbound.ModelGateway
import io.kotest.assertions.nondeterministic.eventually
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.nulls.shouldNotBeNull
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.context.ApplicationContext
import org.springframework.test.context.DynamicPropertyRegistry
import org.springframework.test.context.DynamicPropertySource
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.util.UUID
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.time.Duration.Companion.seconds

@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class SessionApiTest : FunSpec() {
    @Value("\${local.server.port}")
    private var port: Int = 0

    @Autowired
    private lateinit var context: ApplicationContext

    private val http = HttpClient.newHttpClient()
    private val json = JsonMapper.builder().build()

    init {
        extensions(SpringExtension())
        afterSpec { omlx.stop(0) }

        test("without inference.engine there is exactly one gateway, the oMLX one") {
            context.getBeansOfType(ModelGateway::class.java).values.map { it::class } shouldContainExactly
                listOf(OmlxModelGateway::class)
        }

        test("a batch without session opens one and is answered by the model") {
            val first = UUID.randomUUID().toString()
            val second = UUID.randomUUID().toString()

            val receipt = post(sendMessages(null, null, message(first, "2026-09-23T06:00:00Z", "one"), message(second, "2026-09-23T06:01:00Z", "two")))

            receipt.statusCode() shouldBe 200
            val body = json.readTree(receipt.body())
            body["accepted"].strings() shouldContainExactly listOf(first, second)

            val session = awaitMessages(body["sessionId"].asString(), 3)
            session["openedAt"].asString() shouldBe "2026-09-23T06:00:00Z"
            session["messages"].values().map { it["text"].asString() } shouldContainExactly listOf("one", "two", STUB_REPLY)
            session["messages"].values().map { it["role"].asString() } shouldContainExactly listOf("USER", "USER", "ASSISTANT")
            session["messages"][2]["answers"].strings() shouldContainExactly listOf(first, second)
            omlxRequests.last()["messages"].values().map { it["role"].asString() to it["content"].asString() } shouldContainExactly
                listOf("user" to "one", "user" to "two")
            omlxRequests.last()["model"].asString() shouldBe "test-model"
            omlxRequests.last()["chat_template_kwargs"]["enable_thinking"].asBoolean() shouldBe false
        }

        test("a clientGroupRef maps to one session") {
            val ref = "\"group-${UUID.randomUUID()}\""

            val first = json.readTree(post(sendMessages(null, ref, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "a"))).body())
            val second = json.readTree(post(sendMessages(null, ref, message(UUID.randomUUID().toString(), "2026-09-23T06:02:00Z", "b"))).body())

            second["sessionId"] shouldBe first["sessionId"]
        }

        test("a resent message is accepted but stored and answered once") {
            val id = UUID.randomUUID().toString()
            val sessionId = json.readTree(post(sendMessages(null, null, message(id, "2026-09-23T06:00:00Z", "once"))).body())["sessionId"].asString()
            awaitMessages(sessionId, 2)

            val resent = post(sendMessages("\"$sessionId\"", null, message(id, "2026-09-23T06:00:00Z", "once")))

            json.readTree(resent.body())["accepted"].strings() shouldContainExactly listOf(id)
            getSession(sessionId).second.shouldNotBeNull()["messages"].size() shouldBe 2
        }

        test("a message repeated within one batch is stored and answered once") {
            val id = UUID.randomUUID().toString()
            val twice = message(id, "2026-09-23T06:00:00Z", "twice")

            val sessionId = json.readTree(post(sendMessages(null, null, twice, twice)).body())["sessionId"].asString()

            val session = awaitMessages(sessionId, 2)
            session["messages"].values().map { it["text"].asString() } shouldContainExactly listOf("twice", STUB_REPLY)
            session["messages"][1]["answers"].strings() shouldContainExactly listOf(id)
        }

        test("an unknown session is a bad request") {
            val response = post(sendMessages("\"no-such-session\"", null, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "x")))

            response.statusCode() shouldBe 400
            json.readTree(response.body())["code"].asString() shouldBe "unknown-session"
        }

        test("a messageId that is not a lowercase uuid is a bad request") {
            val response = post(sendMessages(null, null, message("not-a-uuid", "2026-09-23T06:00:00Z", "x")))

            response.statusCode() shouldBe 400
            json.readTree(response.body())["code"].asString() shouldBe "invalid-fields"
        }

        test("an unknown session is not found") {
            val (status, body) = getSession("no-such-session")

            status shouldBe 404
            body.shouldNotBeNull()["code"].asString() shouldBe "session-not-found"
        }
    }

    private fun JsonNode.strings(): List<String> = values().map { it.asString() }

    private fun message(id: String, authoredAt: String, text: String) =
        """{"role":"USER","messageId":"$id","authoredAt":"$authoredAt","text":"$text"}"""

    private fun sendMessages(sessionId: String?, clientGroupRef: String?, vararg messages: String) =
        """{"sessionId":$sessionId,"clientGroupRef":$clientGroupRef,"messages":[${messages.joinToString(",")}]}"""

    private fun post(body: String): HttpResponse<String> =
        http.send(
            HttpRequest
                .newBuilder(URI("http://localhost:$port/messages"))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body))
                .build(),
            HttpResponse.BodyHandlers.ofString(),
        )

    private fun getSession(id: String): Pair<Int, JsonNode?> {
        val response = http.send(HttpRequest.newBuilder(URI("http://localhost:$port/sessions/$id")).build(), HttpResponse.BodyHandlers.ofString())
        return response.statusCode() to response.body().takeIf { it.isNotEmpty() }?.let(json::readTree)
    }

    private suspend fun awaitMessages(sessionId: String, count: Int): JsonNode =
        eventually(5.seconds) {
            getSession(sessionId).second.shouldNotBeNull().also { it["messages"].size() shouldBe count }
        }

    companion object {
        const val STUB_REPLY = "stub reply"
        private val omlxRequests = CopyOnWriteArrayList<JsonNode>()
        private val omlx =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/chat/completions") { exchange ->
                    omlxRequests.add(JsonMapper.builder().build().readTree(exchange.requestBody))
                    val reply = """{"choices":[{"message":{"role":"assistant","content":"$STUB_REPLY"}}]}""".toByteArray()
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                start()
            }

        @JvmStatic
        @DynamicPropertySource
        fun properties(registry: DynamicPropertyRegistry) {
            registry.add("omlx.base-url") { "http://127.0.0.1:${omlx.address.port}" }
            registry.add("omlx.model") { "test-model" }
        }
    }
}
