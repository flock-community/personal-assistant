package community.flock.personalassistant.adapter

import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.domain.hardware.GIB
import community.flock.personalassistant.domain.hardware.Hardware
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.boot.test.context.TestConfiguration
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Primary
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse

private val http = HttpClient.newHttpClient()
private val json = JsonMapper.builder().build()

private fun chooseModel(port: Int, serveName: String): HttpResponse<String> =
    http.send(
        HttpRequest
            .newBuilder(URI.create("http://127.0.0.1:$port/models/running"))
            .header("Content-Type", "application/json")
            .POST(HttpRequest.BodyPublishers.ofString("""{"serveName":"$serveName"}"""))
            .build(),
        HttpResponse.BodyHandlers.ofString(),
    )

private fun getModels(port: Int): HttpResponse<String> =
    http.send(HttpRequest.newBuilder(URI.create("http://127.0.0.1:$port/models")).GET().build(), HttpResponse.BodyHandlers.ofString())

@SpringBootTest(
    webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT,
    properties = ["omlx.model=test-model", "personal-assistant.models.running=Some-Other-Model-4bit", "personal-assistant.models.choice-file="],
)
class ModelsApiTest : FunSpec() {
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

    init {
        extensions(SpringExtension())

        test("GET /models fits the six catalog models to a 36 GB M4 Max") {
            val response = getModels(port)

            response.statusCode() shouldBe 200
            val body: JsonNode = json.readTree(response.body())
            body["machine"]["description"].asString() shouldBe "Apple M4 Max"
            body["machine"]["gpuBudgetBytes"].asLong() shouldBe 27 * GIB
            body["contextTokens"].asInt() shouldBe 16000
            body["models"].size() shouldBe 6
            body["models"][1]["name"].asString() shouldBe "Qwen3.8-27B"
            body["models"][1]["serveName"].asString() shouldBe "Qwen3.8-27B-4bit"
            body["models"][1]["recommended"].asBoolean() shouldBe true
            body["models"][1]["fit"].asString() shouldBe "PERFECT"
            body["models"][0]["fit"].asString() shouldBe "TOO_TIGHT"
        }

        test("without a choice file the page is not offered a switch") {
            json.readTree(getModels(port).body())["switchable"].asBoolean() shouldBe false
        }

        test("a running model outside the catalog is named and marks no row") {
            val body = json.readTree(getModels(port).body())

            body["running"].asString() shouldBe "Some-Other-Model-4bit"
            body["models"].values().none { it["running"].asBoolean() } shouldBe true
        }
    }
}

@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT, properties = ["omlx.model=test-model"])
class ModelsHardwareUnknownApiTest : FunSpec() {
    @TestConfiguration
    class NoHardware {
        @Bean
        @Primary
        fun probe() =
            object : HardwareProbe {
                override fun detect(): Hardware? = null
            }
    }

    @Value("\${local.server.port}")
    private var port: Int = 0

    init {
        extensions(SpringExtension())

        test("GET /models answers 409 hardware-unknown when the memory cannot be read") {
            val response = getModels(port)

            response.statusCode() shouldBe 409
            json.readTree(response.body())["code"].asString() shouldBe "hardware-unknown"
        }

        test("POST /models/running answers 409 hardware-unknown when the memory cannot be read") {
            val response = chooseModel(port, "Qwen3.8-27B-4bit")

            response.statusCode() shouldBe 409
            json.readTree(response.body())["code"].asString() shouldBe "hardware-unknown"
        }
    }
}

@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT, properties = ["inference.engine=llama-cpp"])
class ModelsLlamaCppApiTest : FunSpec() {
    @TestConfiguration
    class LinuxDesktop {
        @Bean
        @Primary
        fun probe() =
            object : HardwareProbe {
                override fun detect() = Hardware(description = "Linux desktop", memoryBytes = 64 * GIB, gpuBudgetBytes = 24 * GIB)
            }
    }

    @Value("\${local.server.port}")
    private var port: Int = 0

    init {
        extensions(SpringExtension())

        test("POST /models/running answers 409 not-supported and GET /models is not switchable") {
            val response = chooseModel(port, "Qwen3.8-27B-Q4_K_M")

            response.statusCode() shouldBe 409
            json.readTree(response.body())["code"].asString() shouldBe "not-supported"
            json.readTree(getModels(port).body())["switchable"].asBoolean() shouldBe false
        }
    }
}
