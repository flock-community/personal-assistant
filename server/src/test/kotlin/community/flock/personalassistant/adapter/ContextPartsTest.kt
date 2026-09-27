package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.SessionStateStore
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.ThreadSummary
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import org.springframework.boot.builder.SpringApplicationBuilder
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.nio.file.Files
import java.time.Instant
import java.util.concurrent.CopyOnWriteArrayList

/** context.parts switches the Backstory in part 2, part 4 (recalled Facts), part 6 (session state) and the Thread summaries in part 3 off, for the sparring evaluation (PER-29). */
class ContextPartsTest : FunSpec() {
    private val json = JsonMapper.builder().build()
    private val requests = CopyOnWriteArrayList<JsonNode>()

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/v1/chat/completions") { exchange ->
                requests.add(json.readTree(exchange.requestBody))
                val body = json.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to NO_FACTS)))))
                exchange.responseHeaders.add("Content-Type", "application/json")
                exchange.sendResponseHeaders(200, body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }

    init {
        afterSpec { model.stop(0) }
        beforeTest { requests.clear() }

        test("with all parts on, the reply sees the Backstory, the recalled Fact, the Thread summary and the session state") {
            val (system, current) = replyPrompt()
            system shouldContain "2026-08-01 · asserted · $BACKSTORY"
            current shouldContain "2026-09-01 · asserted · Anouk lives in Lisbon."
            current shouldContain SUMMARY
            current shouldContain "Session state:\nIntent: Plan the visit"
        }

        test("with backstory off, part 2 shows no Backstory, and Recall may still find the Fact") {
            val (system, _) = replyPrompt("--context.parts.backstory=false")
            system shouldNotContain "What the user has told you about their life"
        }

        test("with recalled off, the reply sees no recalled Fact and stores none as recalled") {
            val (_, current, recalled) = replyPrompt("--context.parts.recalled=false")
            current shouldNotContain "Anouk lives in Lisbon."
            recalled.shouldBeEmpty()
        }

        test("with session-state off, the reply sees no session state") {
            val (_, current) = replyPrompt("--context.parts.session-state=false")
            current shouldNotContain "Session state:"
        }

        test("with thread-summaries off, the reply sees the Thread but not its summary") {
            val (_, current) = replyPrompt("--context.parts.thread-summaries=false")
            current shouldContain "Family"
            current shouldNotContain SUMMARY
        }
    }

    private data class ReplyPrompt(val system: String, val current: String, val recalled: List<FactId>)

    /** The system message and last user turn of the reply request, and the Facts the reply stored as recalled, after one batch that matches a stored Fact, in a Session with an intent, on a Thread with a summary. */
    private fun replyPrompt(vararg args: String): ReplyPrompt {
        val db = Files.createTempDirectory("context-parts").resolve("personal-assistant.sqlite")
        SpringApplicationBuilder(Application::class.java).run(
            "--server.port=0",
            "--personal-assistant.db-path=$db",
            "--omlx.base-url=http://127.0.0.1:${model.address.port}",
            "--omlx.model=test-model",
            *args,
        ).use { app ->
            val sessions = app.getBean(SessionRepository::class.java)
            app.getBean(FactStore::class.java).save(
                Fact(FactId.mint(), "Anouk lives in Lisbon.", Subject.User, Provenance.ASSERTED, Instant.parse("2026-09-01T08:00:00Z"), null, null, MessageId.mint(), null),
            )
            app.getBean(FactStore::class.java).save(
                Fact(FactId.mint(), BACKSTORY, Subject.User, Provenance.ASSERTED, Instant.parse("2026-08-01T08:00:00Z"), null, null, MessageId.mint(), null, part = ModelPart.BACKSTORY),
            )
            val sessionId = sessions.open(Session(SessionId.mint(), Instant.parse("2026-09-20T08:00:00Z"), null, emptyList()))
            val thread = Thread(ThreadId.mint(), "Family").also(app.getBean(ThreadStore::class.java)::save)
            sessions.update(sessionId) { it.copy(threadId = thread.id) }
            app.getBean(ThreadSummaryStore::class.java).save(ThreadSummary(thread.id, SUMMARY, emptyList()))
            app.getBean(SessionStateStore::class.java).save(sessionId, SessionState("Plan the visit", null, emptyList(), emptyList(), emptyList()))
            val batch = sessions.append(sessionId, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:00:00Z"), "When do I visit Anouk in Lisbon?")))

            app.getBean(ReplyService::class.java).replyNow(sessionId, batch)

            val reply = checkNotNull(sessions.find(sessionId)).messages.last() as AssistantMessage
            val turns = requests.first()["messages"].values().toList()
            return ReplyPrompt(turns.first()["content"].asString(), turns.last()["content"].asString(), reply.recalled)
        }
    }

    companion object {
        private const val BACKSTORY = "I work as a nurse."
        private const val SUMMARY = "Anouk moved to Lisbon and visits are planned around her work."
        private const val NO_FACTS = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"""
    }
}
