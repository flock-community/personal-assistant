package community.flock.personalassistant.adapter.outbound.inference

import ch.qos.logback.classic.Logger
import ch.qos.logback.classic.spi.ILoggingEvent
import ch.qos.logback.core.read.ListAppender
import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.application.port.outbound.BackstoryClassifier
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.UnparseableBackstoryClassification
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.BackstoryClassificationPrompts
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.assertions.throwables.shouldThrow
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
            // PER-109: reply never gets a decoding override -- only classify() can receive one, and only via an
            // explicit argument no shipped call site passes.
            request.has("temperature") shouldBe false
            request.has("top_p") shouldBe false
            request.has("seed") shouldBe false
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

        // PER-106 candidate (a) prototype, off by default: wiring only, not classification quality (no model here).
        test("classify sends the Statement alone, under the backstory_classification schema, and parses the answer") {
            val gateway = context.getBean(BackstoryClassifier::class.java)

            val backstory = gateway.classify("I opened my own bakery this spring.")

            backstory shouldBe true
            val request = requests.last()
            request["response_format"]["json_schema"]["name"].asString() shouldBe "backstory_classification"
            request["messages"].values().map { it["role"].asString() to it["content"].asString() } shouldContainExactly
                listOf("system" to BackstoryClassificationPrompts.build("").instruction, "user" to "I opened my own bakery this spring.")
            request.has("model") shouldBe false
            request.has("temperature") shouldBe false
            request.has("top_p") shouldBe false
            request.has("seed") shouldBe false
        }

        // PER-109: the classify-only decoding override, unused by any shipped call site (BackstoryReclassification
        // never passes it) -- exercised here only to prove the fields serialize when set and vanish when they aren't.
        test("classify sends temperature/top_p/seed only when given an override") {
            val gateway = context.getBean(BackstoryClassifier::class.java)

            gateway.classify("I opened my own bakery this spring.", temperature = 0.0, topP = 0.1, seed = 42)

            val request = requests.last()
            request["temperature"].asDouble() shouldBe 0.0
            request["top_p"].asDouble() shouldBe 0.1
            request["seed"].asInt() shouldBe 42
        }

        test("classify throws a dedicated exception when the response does not parse") {
            val gateway = context.getBean(BackstoryClassifier::class.java)

            shouldThrow<UnparseableBackstoryClassification> { gateway.classify(MALFORMED_STATEMENT) }
        }

        test("a Recall query is embedded with the retrieval instruction") {
            val gateway = context.getBean(ModelGateway::class.java)

            gateway.embedQuery("How do I get to work?")

            val input = embeddingRequests.last()["input"].values().single().asString()
            input shouldStartWith "Instruct: "
            input shouldEndWith "\nQuery:How do I get to work?"
        }
    }

    companion object {
        const val STUB_REPLY = "stub reply"
        // PER-106 candidate (a) prototype: a statement the stub server answers with an unparseable body.
        const val MALFORMED_STATEMENT = "trigger a malformed backstory_classification response"
        private val requests = CopyOnWriteArrayList<JsonNode>()
        private val embeddingRequests = CopyOnWriteArrayList<JsonNode>()
        private val llamaServer =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/chat/completions") { exchange ->
                    val request = JsonMapper.builder().build().readTree(exchange.requestBody)
                    requests.add(request)
                    val content =
                        when {
                            !request.has("response_format") || request["response_format"]["json_schema"]["name"].asString() != "backstory_classification" -> STUB_REPLY
                            request["messages"].values().last()["content"].asString() == MALFORMED_STATEMENT -> "not json"
                            else -> """{\"backstory\": true}"""
                        }
                    val reply =
                        """{"choices":[{"message":{"role":"assistant","content":"$content"}}],"timings":{"cache_n":3400,"prompt_n":12,"prompt_ms":85.5}}"""
                            .toByteArray()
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
