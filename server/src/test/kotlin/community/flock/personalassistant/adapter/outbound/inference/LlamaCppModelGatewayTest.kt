package community.flock.personalassistant.adapter.outbound.inference

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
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
    }

    companion object {
        const val STUB_REPLY = "stub reply"
        private val requests = CopyOnWriteArrayList<JsonNode>()
        private val llamaServer =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/chat/completions") { exchange ->
                    requests.add(JsonMapper.builder().build().readTree(exchange.requestBody))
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
            registry.add("inference.engine") { "llama-cpp" }
            registry.add("llama-cpp.base-url") { "http://127.0.0.1:${llamaServer.address.port}" }
        }
    }
}
