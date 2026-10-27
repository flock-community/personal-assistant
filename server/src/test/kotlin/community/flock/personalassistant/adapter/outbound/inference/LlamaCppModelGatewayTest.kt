package community.flock.personalassistant.adapter.outbound.inference

import ch.qos.logback.classic.Logger
import ch.qos.logback.classic.spi.ILoggingEvent
import ch.qos.logback.core.read.ListAppender
import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ModelSwitch
import community.flock.personalassistant.application.port.outbound.ServedModels
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldEndWith
import io.kotest.matchers.string.shouldStartWith
import org.slf4j.LoggerFactory
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.context.ApplicationContext
import org.springframework.test.context.DynamicPropertyRegistry
import org.springframework.test.context.DynamicPropertySource
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.time.Instant
import java.util.concurrent.CopyOnWriteArrayList

@SpringBootTest
class LlamaCppModelGatewayTest : FunSpec() {
    @Autowired
    private lateinit var context: ApplicationContext

    init {
        extensions(SpringExtension())
        afterSpec { llamaServer.stop(0) }

        test("inference.engine=llama-cpp gives exactly one gateway, the llama.cpp one") {
            context.getBeansOfType(ModelGateway::class.java).values.map { it::class } shouldContainExactly
                listOf(LlamaCppModelGateway::class)
        }

        test("a reply sends the conversation to llama-server with thinking off") {
            val gateway = context.getBean(ModelGateway::class.java)
            val at = Instant.parse("2026-09-24T06:00:00Z")

            val reply =
                gateway.reply(
                    Context(
                        "framing",
                        listOf(
                            UserMessage(MessageId.mint(), at, "one"),
                            AssistantMessage(MessageId.mint(), at, "ok", emptyList()),
                            UserMessage(MessageId.mint(), at, "two"),
                        ),
                    ),
                )

            reply shouldBe STUB_REPLY
            val request = requests.last()
            request["messages"].values().map { it["role"].asString() to it["content"].asString() } shouldContainExactly
                listOf("system" to "framing", "user" to "one", "assistant" to "ok", "user" to "two")
            request["chat_template_kwargs"]["enable_thinking"].asBoolean() shouldBe false
            request.has("model") shouldBe false
        }

        test("a reply logs the prompt tokens llama-server processed and reused, and its prompt time") {
            val gateway = context.getBean(ModelGateway::class.java)
            val logged = ListAppender<ILoggingEvent>().apply { start() }
            (LoggerFactory.getLogger(LlamaCppModelGateway::class.java) as Logger).addAppender(logged)

            gateway.reply(Context("framing", listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-24T06:00:00Z"), "one"))))

            logged.list.map { it.formattedMessage } shouldContainExactly
                listOf("llama-server prompt call=reply processedTokens=12 reusedTokens=3400 promptMs=85.5")
        }

        test("Statements are embedded as they are, in order, by the embedding server") {
            val gateway = context.getBean(ModelGateway::class.java)

            val vectors = gateway.embedStatements(listOf("I bike to work.", "Anouk lives in Lisbon."))

            vectors.map { it.toList() } shouldContainExactly listOf(listOf(0f, 1f), listOf(1f, 0f))
            val request = embeddingRequests.last()
            request["input"].values().map { it.asString() } shouldContainExactly listOf("I bike to work.", "Anouk lives in Lisbon.")
            request.has("model") shouldBe false
        }

        test("a Recall query is embedded with the retrieval instruction") {
            val gateway = context.getBean(ModelGateway::class.java)

            gateway.embedQuery("How do I get to work?")

            val input = embeddingRequests.last()["input"].values().single().asString()
            input shouldStartWith "Instruct: "
            input shouldEndWith "\nQuery:How do I get to work?"
        }

        test("the model llama-server started with is the one model listed, and the current one") {
            val gateway = context.getBean(ModelGateway::class.java)

            gateway.models() shouldBe ServedModels(SERVED_MODEL, listOf(SERVED_MODEL))
        }

        test("llama-server cannot switch: another model is Fixed, the current one is a switch to itself") {
            val gateway = context.getBean(ModelGateway::class.java)

            gateway.switchModel("Qwen3.8-27B-Q4_K_M") shouldBe ModelSwitch.Fixed
            gateway.switchModel(SERVED_MODEL) shouldBe ModelSwitch.Switched(ServedModels(SERVED_MODEL, listOf(SERVED_MODEL)))
        }
    }

    companion object {
        const val STUB_REPLY = "stub reply"
        private const val SERVED_MODEL = "gemma-4-26b-a4b-it-Q4_K_M"
        private val requests = CopyOnWriteArrayList<JsonNode>()
        private val embeddingRequests = CopyOnWriteArrayList<JsonNode>()
        private val llamaServer =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/chat/completions") { exchange ->
                    requests.add(JsonMapper.builder().build().readTree(exchange.requestBody))
                    val reply =
                        """{"choices":[{"message":{"role":"assistant","content":"$STUB_REPLY"}}],"timings":{"cache_n":3400,"prompt_n":12,"prompt_ms":85.5}}"""
                            .toByteArray()
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                createContext("/v1/models") { exchange ->
                    val reply = """{"object":"list","data":[{"id":"$SERVED_MODEL","object":"model","owned_by":"llamacpp"}]}""".toByteArray()
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                // Out of order, as the OpenAI API allows: the gateway sorts by index.
                createContext("/v1/embeddings") { exchange ->
                    val request = JsonMapper.builder().build().readTree(exchange.requestBody)
                    embeddingRequests.add(request)
                    val data =
                        request["input"].values().mapIndexed { index, _ -> """{"index":$index,"embedding":${if (index == 0) "[0.0,1.0]" else "[1.0,0.0]"}}""" }.reversed()
                    val reply = """{"data":[${data.joinToString(",")}]}""".toByteArray()
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                start()
            }

        @JvmStatic
        @DynamicPropertySource
        fun properties(registry: DynamicPropertyRegistry) {
            registry.add("inference.engine") { "llama-cpp" }
            registry.add("llama-cpp.base-url") { "http://127.0.0.1:${llamaServer.address.port}" }
            registry.add("llama-cpp.embedding-base-url") { "http://127.0.0.1:${llamaServer.address.port}" }
        }
    }
}
