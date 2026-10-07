package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.application.service.RunningModel
import community.flock.personalassistant.domain.hardware.GIB
import community.flock.personalassistant.domain.hardware.Hardware
import io.kotest.assertions.nondeterministic.eventually
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.boot.test.context.TestConfiguration
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Primary
import org.springframework.test.context.DynamicPropertyRegistry
import org.springframework.test.context.DynamicPropertySource
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.nio.file.Files
import java.util.UUID
import java.util.concurrent.CopyOnWriteArrayList
import kotlin.time.Duration.Companion.seconds

private const val FITS = "Qwen3.8-27B-4bit"
private const val TOO_LARGE_MODEL = "Qwen3.8-Flash-Next-4bit"

@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class ModelSwitchApiTest : FunSpec() {
    @TestConfiguration
    class MacStudio {
        @Bean
        @Primary
        fun probe() =
            object : HardwareProbe {
                override fun detect() = Hardware.appleSilicon("Apple M4 Max", 36 * GIB, 0)
            }
    }

    @Value("\${local.server.port}")
    private var port: Int = 0

    @Autowired
    private lateinit var runningModel: RunningModel

    private val http = HttpClient.newHttpClient()
    private val json = JsonMapper.builder().build()

    init {
        extensions(SpringExtension())
        afterSpec { chatServer.stop(0) }
        beforeTest {
            runningModel.switchTo("test-model")
            Files.writeString(choiceFile, "test-model\n")
        }

        test("a refused switch answers 409 with its code and changes nothing") {
            switchTo("nope").let { it.statusCode() to code(it) } shouldBe (409 to "unknown-model")
            switchTo("gemma-4-12B-it-4bit").let { it.statusCode() to code(it) } shouldBe (409 to "not-on-disk")
            switchTo(TOO_LARGE_MODEL).let { it.statusCode() to code(it) } shouldBe (409 to "too-large")

            runningInOverview() shouldBe "test-model"
            Files.readString(choiceFile) shouldBe "test-model\n"
        }

        test("a chat request goes to the model that is running when it is sent") {
            send("before the switch")
            awaitReplyModel("before the switch") shouldBe "test-model"

            val switched = switchTo(FITS)

            switched.statusCode() shouldBe 200
            val overview = json.readTree(switched.body())
            overview["running"].asString() shouldBe FITS
            overview["switchable"].asBoolean() shouldBe true
            overview["models"].values().filter { it["running"].asBoolean() }.map { it["serveName"].asString() } shouldBe listOf(FITS)
            send("after the switch")
            awaitReplyModel("after the switch") shouldBe FITS
            Files.readString(choiceFile) shouldBe "$FITS\n"
            runningInOverview() shouldBe FITS
        }
    }

    private fun switchTo(serveName: String): HttpResponse<String> =
        http.send(
            HttpRequest
                .newBuilder(URI("http://127.0.0.1:$port/models/running"))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString("""{"serveName":"$serveName"}"""))
                .build(),
            HttpResponse.BodyHandlers.ofString(),
        )

    private fun code(response: HttpResponse<String>) = json.readTree(response.body())["code"].asString()

    private fun runningInOverview() =
        json.readTree(http.send(HttpRequest.newBuilder(URI("http://127.0.0.1:$port/models")).build(), HttpResponse.BodyHandlers.ofString()).body())["running"].asString()

    private fun send(text: String) {
        val message = """{"role":"USER","messageId":"${UUID.randomUUID()}","authoredAt":"2026-09-23T06:00:00Z","text":"$text"}"""
        http.send(
            HttpRequest
                .newBuilder(URI("http://127.0.0.1:$port/messages"))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString("""{"sessionId":null,"clientGroupRef":null,"messages":[$message]}"""))
                .build(),
            HttpResponse.BodyHandlers.ofString(),
        ).statusCode() shouldBe 200
    }

    private suspend fun awaitReplyModel(text: String): String =
        eventually(5.seconds) {
            chatRequests.single { !it.has("response_format") && it["messages"].values().last()["content"].asString().endsWith(text) }["model"].asString()
        }

    companion object {
        private val chatRequests = CopyOnWriteArrayList<JsonNode>()
        private val modelDir = Files.createTempDirectory("models").also { dir ->
            listOf(FITS, TOO_LARGE_MODEL).forEach { Files.createFile(Files.createDirectory(dir.resolve(it)).resolve("config.json")) }
        }
        private val choiceFile = Files.createTempDirectory("choice").resolve(".model").also { Files.writeString(it, "test-model\n") }

        private val chatServer =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/embeddings") { exchange ->
                    val mapper = JsonMapper.builder().build()
                    val inputs = mapper.readTree(exchange.requestBody)["input"].size()
                    val reply = mapper.writeValueAsBytes(mapOf("data" to (0 until inputs).map { mapOf("index" to it, "embedding" to listOf(0f, 0f, 1f)) }))
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                createContext("/v1/chat/completions") { exchange ->
                    val mapper = JsonMapper.builder().build()
                    val request = mapper.readTree(exchange.requestBody).also(chatRequests::add)
                    val content = if (request.has("response_format")) """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}""" else "stub reply"
                    val reply = mapper.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to content)))))
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                start()
            }

        @JvmStatic
        @DynamicPropertySource
        fun properties(registry: DynamicPropertyRegistry) {
            registry.add("omlx.base-url") { "http://127.0.0.1:${chatServer.address.port}" }
            registry.add("omlx.model") { "test-model" }
            registry.add("personal-assistant.models.model-dir") { modelDir.toString() }
            registry.add("personal-assistant.models.choice-file") { choiceFile.toString() }
        }
    }
}
