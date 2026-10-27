package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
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
import java.time.Instant
import java.util.concurrent.CopyOnWriteArrayList

// ADR 0024: the user switches the chat model among the models oMLX serves.
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class ModelSwitchTest : FunSpec() {
    @Value("\${local.server.port}")
    private var port: Int = 0

    @Autowired
    private lateinit var gateway: ModelGateway

    private val http = HttpClient.newHttpClient()
    private val json = JsonMapper.builder().build()

    init {
        extensions(SpringExtension())
        afterSpec { omlx.stop(0) }
        beforeTest {
            modelsDown = false
            gateway.switchModel(QWEN)
        }

        test("GET /models lists the chat models oMLX serves, without the embedding model, and the current one") {
            val response = get("/models")

            response.statusCode() shouldBe 200
            val body = json.readTree(response.body())
            body["current"].asString() shouldBe QWEN
            body["available"].values().map { it.asString() } shouldContainExactly listOf(QWEN, GEMMA)
        }

        test("PUT /models/current switches the model the next reply names") {
            val response = put("/models/current", """{"name":"$GEMMA"}""")

            response.statusCode() shouldBe 200
            json.readTree(response.body())["current"].asString() shouldBe GEMMA
            json.readTree(get("/models").body())["current"].asString() shouldBe GEMMA

            gateway.reply(Context("framing", listOf(UserMessage(MessageId.mint(), Instant.parse("2026-10-25T09:00:00Z"), "hi"))))

            requests.last()["model"].asString() shouldBe GEMMA
        }

        test("a model oMLX does not serve is refused with 400 model-not-served, and the current model stays") {
            val response = put("/models/current", """{"name":"Qwen3-Embedding-0.6B-8bit"}""")

            response.statusCode() shouldBe 400
            json.readTree(response.body())["code"].asString() shouldBe "model-not-served"
            json.readTree(get("/models").body())["current"].asString() shouldBe QWEN
        }

        test("503 models-unavailable when oMLX does not list its models") {
            modelsDown = true

            val listed = get("/models")
            val switched = put("/models/current", """{"name":"$GEMMA"}""")

            listed.statusCode() shouldBe 503
            json.readTree(listed.body())["code"].asString() shouldBe "models-unavailable"
            switched.statusCode() shouldBe 503
        }
    }

    private fun get(path: String): HttpResponse<String> =
        http.send(HttpRequest.newBuilder(URI("http://127.0.0.1:$port$path")).GET().build(), HttpResponse.BodyHandlers.ofString())

    private fun put(path: String, body: String): HttpResponse<String> =
        http.send(
            HttpRequest.newBuilder(URI("http://127.0.0.1:$port$path"))
                .header("Content-Type", "application/json")
                .PUT(HttpRequest.BodyPublishers.ofString(body))
                .build(),
            HttpResponse.BodyHandlers.ofString(),
        )

    companion object {
        private const val QWEN = "Qwen3.8-27B-4bit"
        private const val GEMMA = "gemma-4-26b-a4b-it-4bit"
        private val requests = CopyOnWriteArrayList<JsonNode>()

        @Volatile
        private var modelsDown = false

        private val omlx =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/models") { exchange ->
                    if (modelsDown) {
                        exchange.sendResponseHeaders(503, -1)
                        exchange.close()
                        return@createContext
                    }
                    val reply =
                        """{"object":"list","data":[{"id":"$QWEN","object":"model"},{"id":"Qwen3-Embedding-0.6B-8bit","object":"model"},{"id":"$GEMMA","object":"model"}]}"""
                            .toByteArray()
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                createContext("/v1/chat/completions") { exchange ->
                    requests.add(JsonMapper.builder().build().readTree(exchange.requestBody))
                    val reply = """{"choices":[{"message":{"role":"assistant","content":"stub reply"}}]}""".toByteArray()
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
            registry.add("omlx.model") { QWEN }
        }
    }
}
