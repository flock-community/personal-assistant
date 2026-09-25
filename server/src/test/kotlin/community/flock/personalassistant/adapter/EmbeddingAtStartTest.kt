package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ConfigurableApplicationContext
import java.net.InetSocketAddress
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant

/** ADR 0017, Backfill: a current Fact without an embedding gets one when the backend starts. */
class EmbeddingAtStartTest : FunSpec() {
    @Volatile
    private var embeddingsDown = false

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/v1/embeddings") { exchange ->
                exchange.requestBody.readAllBytes()
                val body = """{"data":[{"index":0,"embedding":[0.6,0.8]}]}""".toByteArray()
                if (embeddingsDown) {
                    exchange.sendResponseHeaders(503, -1)
                    exchange.close()
                    return@createContext
                }
                exchange.responseHeaders.add("Content-Type", "application/json")
                exchange.sendResponseHeaders(200, body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }

    init {
        afterSpec { model.stop(0) }

        test("a current Fact without an embedding is embedded at start, and a superseded one is not") {
            val db = Files.createTempDirectory("embedding-at-start").resolve("personal-assistant.sqlite")
            val current = fact("I bike to work.", validTo = null)
            val superseded = fact("I drive to work.", validTo = Instant.parse("2026-09-10T08:00:00Z"))
            embeddingsDown = true
            start(db).use { app ->
                app.getBean(FactStore::class.java).apply {
                    save(current)
                    save(superseded)
                }
            }

            embeddingsDown = false
            start(db).use { app ->
                val facts = app.getBean(FactStore::class.java)
                facts.findById(current.id)!!.embedding shouldBe floatArrayOf(0.6f, 0.8f)
                facts.findById(superseded.id)!!.embedding.shouldBeNull()
            }
        }
    }

    private fun fact(statement: String, validTo: Instant?) =
        Fact(FactId.mint(), statement, Subject.User, Provenance.ASSERTED, Instant.parse("2026-09-01T08:00:00Z"), validTo, null, MessageId.mint(), null)

    // Arguments, because the build sets personal-assistant.db-path as a system property, which outranks default properties.
    private fun start(db: Path): ConfigurableApplicationContext =
        SpringApplicationBuilder(Application::class.java).run(
            "--server.port=0",
            "--personal-assistant.db-path=$db",
            "--omlx.base-url=http://127.0.0.1:${model.address.port}",
            "--omlx.model=test-model",
        )
}
