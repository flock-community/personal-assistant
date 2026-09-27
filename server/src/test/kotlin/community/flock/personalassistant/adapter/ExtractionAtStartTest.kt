package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.PendingExtraction
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ConfigurableApplicationContext
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant
import java.util.concurrent.CopyOnWriteArrayList

/** ADR 0015, Restart: a reply whose Extraction did not run gets it when the backend starts again. */
class ExtractionAtStartTest : FunSpec() {
    private val json = JsonMapper.builder().build()
    private val extractionRequests = CopyOnWriteArrayList<JsonNode>()

    @Volatile
    private var answer: Pair<Int, String> = 200 to NO_FACTS

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/v1/chat/completions") { exchange ->
                extractionRequests.add(json.readTree(exchange.requestBody))
                val (status, content) = answer
                val body =
                    if (status == 200) {
                        json.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to content)))))
                    } else {
                        ByteArray(0)
                    }
                exchange.responseHeaders.add("Content-Type", "application/json")
                exchange.sendResponseHeaders(status, if (body.isEmpty()) -1 else body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }

    init {
        afterSpec { model.stop(0) }
        beforeTest { extractionRequests.clear() }

        test("a reply whose Extraction did not run gets its Facts after a restart") {
            val db = newDb()
            val earlier = fact("Anouk lives in Lisbon.")
            val (question, reply) = start(db).use { app -> storeReplyWithoutExtraction(app, "I visit Anouk in May", recalled = earlier) }

            answer = 200 to """{"thread":"Family","intent":"Plan the visit","statements":[{"message":0,"text":"I visit Anouk in May."}],"supersedes":[],"corrects":[]}"""
            start(db).use { app ->
                app.getBean(FactStore::class.java).findByMessages(listOf(question.id)).map { it.statement } shouldContainExactly listOf("I visit Anouk in May.")
                app.getBean(SessionRepository::class.java).pendingExtractions().shouldBeEmpty()
            }

            val turns = extractionRequests.single()["messages"].values().map { it["role"].asString() to it["content"].asString() }
            turns.map { it.first } shouldContainExactly listOf("system", "user", "assistant", "user")
            turns[1].second shouldBe
                "Current time: 2026-09-20 11:00 (Europe/Athens)\n\n" +
                "Facts the user stated earlier, one per line (date · provenance · statement):\n2026-09-01 · asserted · Anouk lives in Lisbon.\n\n${question.text}"
            turns[2].second shouldBe reply.text
            turns[3].second shouldContain "Messages:\n[0] I visit Anouk in May"
            turns[3].second shouldContain "Known facts:\n[0] Anouk lives in Lisbon."
        }

        test("a restarted Extraction sees the Preferences in part 2 and as known Facts, and stores a Preference as one") {
            val db = newDb()
            val (question, _) =
                start(db).use { app ->
                    app.getBean(FactStore::class.java).save(fact("I want to be called Jules.").copy(part = ModelPart.PREFERENCE))
                    storeReplyWithoutExtraction(app, "Answer me in English")
                }

            answer = 200 to """{"thread":"","intent":"","statements":[{"message":0,"text":"I want answers in English.","preference":true}],"supersedes":[],"corrects":[]}"""
            start(db).use { app ->
                val stored = app.getBean(FactStore::class.java).findByMessages(listOf(question.id)).single()
                stored.part shouldBe ModelPart.PREFERENCE
                stored.threadId.shouldBeNull()
            }

            val turns = extractionRequests.single()["messages"].values().map { it["content"].asString() }
            turns[0] shouldContain "The user's preferences, one per line (date · provenance · statement):\n2026-09-01 · asserted · I want to be called Jules."
            turns[3] shouldContain "Known facts:\n[0] I want to be called Jules."
        }

        test("a long input continues after the chunks whose Extraction ran before the restart") {
            val db = newDb()
            // Six paragraphs of 1,715 estimated tokens: over part 7's limit, so Extraction reads them as six chunks.
            val paragraphs = (1..6).map { "Paragraph $it ".padEnd(6_000, 'w') }
            start(db).use { app ->
                val (_, reply) = storeReplyWithoutExtraction(app, paragraphs.joinToString("\n\n"))
                repeat(4) { app.getBean(SessionRepository::class.java).chunkExtracted(reply.id) }
            }

            start(db).use { app -> app.getBean(SessionRepository::class.java).pendingExtractions().shouldBeEmpty() }

            val instructions = extractionRequests.map { it["messages"].values().last()["content"].asString() }
            instructions.size shouldBe 2
            instructions[0] shouldContain "part 5 of 6"
            instructions[0] shouldContain "Messages:\n[0] ${paragraphs[4]}"
            instructions[1] shouldContain "part 6 of 6"
            instructions[1] shouldContain "Messages:\n[0] ${paragraphs[5]}"
        }

        test("output that does not parse marks the Extraction done and writes nothing") {
            val db = newDb()
            val (question, _) = start(db).use { app -> storeReplyWithoutExtraction(app, "Garbled at start") }

            answer = 200 to "not json"
            start(db).use { app ->
                app.getBean(FactStore::class.java).findByMessages(listOf(question.id)).shouldBeEmpty()
                app.getBean(SessionRepository::class.java).pendingExtractions().shouldBeEmpty()
            }
        }

        test("an Extraction the model could not answer stays pending for the next start") {
            val db = newDb()
            val (_, reply) = start(db).use { app -> storeReplyWithoutExtraction(app, "Model is down") }

            answer = 503 to ""
            start(db).use { app ->
                app.getBean(SessionRepository::class.java).pendingExtractions().map { it.replyId } shouldContainExactly listOf(reply.id)
            }
        }
    }

    private fun newDb(): Path = Files.createTempDirectory("extraction-at-start").resolve("personal-assistant.sqlite")

    /** The state the backend leaves when it stops between the reply and its Extraction. */
    private fun storeReplyWithoutExtraction(app: ConfigurableApplicationContext, text: String, recalled: Fact? = null): Pair<UserMessage, AssistantMessage> {
        val sessions = app.getBean(SessionRepository::class.java)
        recalled?.let(app.getBean(FactStore::class.java)::save)
        val sessionId = sessions.open(Session(SessionId.mint(), Instant.parse("2026-09-20T08:00:00Z"), null, emptyList()))
        val question = UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:00:00Z"), text)
        val reply = AssistantMessage(MessageId.mint(), Instant.parse("2026-09-20T08:00:05Z"), "stub reply", listOf(question.id), listOfNotNull(recalled?.id))
        sessions.append(sessionId, listOf(question))
        sessions.appendReply(sessionId, reply)
        sessions.pendingExtractions() shouldContainExactly listOf(PendingExtraction(sessionId, reply.id))
        return question to reply
    }

    private fun fact(statement: String) =
        Fact(FactId.mint(), statement, Subject.User, Provenance.ASSERTED, Instant.parse("2026-09-01T08:00:00Z"), null, null, MessageId.mint(), null)

    // Arguments, because the build sets personal-assistant.db-path as a system property, which outranks default properties.
    private fun start(db: Path): ConfigurableApplicationContext =
        SpringApplicationBuilder(Application::class.java).run(
            "--server.port=0",
            "--personal-assistant.db-path=$db",
            "--omlx.base-url=http://127.0.0.1:${model.address.port}",
            "--omlx.model=test-model",
        )

    companion object {
        private const val NO_FACTS = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"""
    }
}
