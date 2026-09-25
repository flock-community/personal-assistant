package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.inbound.SendMessagesCommand
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.RelationStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.application.service.ConsolidationService
import community.flock.personalassistant.application.service.EraseService
import community.flock.personalassistant.application.service.SessionService
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompts
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Relation
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.assertions.nondeterministic.eventually
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldContainExactlyInAnyOrder
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.nulls.shouldNotBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ConfigurableApplicationContext
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import kotlin.time.Duration.Companion.seconds

/** Consolidation writes Thread summaries when a Session closes; Erase writes again every summary made from the erased Fact (ADR 0001). */
class ConsolidationTest : FunSpec() {
    private val json = JsonMapper.builder().build()
    private val requests = CopyOnWriteArrayList<JsonNode>()

    @Volatile
    private var summaryStatus = 200

    @Volatile
    private var extraction = NO_FACTS

    @Volatile
    private var summaryMillis = 0L
    private val summariesInFlight = AtomicInteger()
    private val mostSummariesInFlight = AtomicInteger()

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/v1/chat/completions") { exchange ->
                val request = json.readTree(exchange.requestBody).also(requests::add)
                val (status, content) =
                    when {
                        request.isSummary() -> {
                            mostSummariesInFlight.accumulateAndGet(summariesInFlight.incrementAndGet(), ::maxOf)
                            java.lang.Thread.sleep(summaryMillis)
                            summariesInFlight.decrementAndGet()
                            summaryStatus to "Summary of: ${request["messages"][1]["content"].asString()}"
                        }
                        request.has("response_format") -> 200 to extraction
                        else -> 200 to "stub reply"
                    }
                val body =
                    if (status == 200) json.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to content))))) else ByteArray(0)
                exchange.responseHeaders.add("Content-Type", "application/json")
                exchange.sendResponseHeaders(status, if (body.isEmpty()) -1 else body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            // Requests are handled at the same time, as the model server does, so overlapping summary writes would show.
            executor = Executors.newVirtualThreadPerTaskExecutor()
            start()
        }

    init {
        afterSpec { model.stop(0) }
        beforeTest {
            requests.clear()
            summaryStatus = 200
            extraction = NO_FACTS
            summaryMillis = 0L
            mostSummariesInFlight.set(0)
        }

        test("closing a Session writes the summary of its Thread from the Thread's current Facts but its Terms, and the next reply shows it in part 3") {
            start(newDb()).use { app ->
                val thread = thread(app, "House move")
                val current = fact(app, "We move in March.", thread)
                fact(app, "We move in February.", thread, validTo = Instant.parse("2026-09-02T08:00:00Z"))
                fact(app, "The spot is the new house.", thread, part = ModelPart.TERM)
                fact(app, "Anouk lives in Lisbon.", thread(app, "Family"))

                app.getBean(SessionService::class.java).close(session(app, thread))

                val summary = awaitSummary(app, thread)
                summary.madeFrom shouldContainExactly listOf(current.id)
                summary.text shouldBe "Summary of: Thread: House move\n\nFacts, one per line (date · provenance · statement):\n2026-09-01 · asserted · We move in March."

                val next = session(app, thread)
                app.getBean(SessionService::class.java).send(SendMessagesCommand(next, null, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:00:00Z"), "Back to the move"))))
                eventually(5.seconds) {
                    replyRequests().lastOrNull().shouldNotBeNull()["messages"][0]["content"].asString() shouldContain
                        "The thread of this conversation:\n- House move\n\n" +
                        "Lexicon of House move, one term per line (date · provenance · statement):\n2026-09-01 · asserted · The spot is the new house.\n\n" +
                        "Summary of House move:\n${summary.text}"
                }
            }
        }

        test("erasing a Fact writes the summary made from it again from the Facts that remain") {
            start(newDb()).use { app ->
                val thread = thread(app, "Work")
                val erased = fact(app, "My manager is Pieter.", thread)
                val kept = fact(app, "I work at Acme.", thread)
                app.getBean(SessionService::class.java).close(session(app, thread))
                awaitSummary(app, thread).text shouldContain erased.statement

                app.getBean(EraseService::class.java).erase(erased.id)

                app.getBean(FactStore::class.java).findById(erased.id).shouldBeNull()
                val rewritten = app.getBean(ThreadSummaryStore::class.java).find(thread.id).shouldNotBeNull()
                rewritten.madeFrom shouldContainExactly listOf(kept.id)
                rewritten.text shouldContain kept.statement
                rewritten.text shouldNotContain erased.statement
                summaryRequests().last()["messages"][1]["content"].asString() shouldNotContain erased.statement
            }
        }

        test("Erase Subject destroys the Facts about the Relation, the link Facts that name it, and the Relation, and leaves no reference to it") {
            start(newDb()).use { app ->
                val relations = app.getBean(RelationStore::class.java)
                val facts = app.getBean(FactStore::class.java)
                val (alice, al) = relations.named("Alice") to relations.named("Al")
                val thread = thread(app, "Family")
                val about = fact(app, "Alice moves to Utrecht.", thread, subject = Subject.Relation(alice.id))
                val link = fact(app, "Al is Alice.", thread, subject = Subject.Relation(al.id), linkedTo = alice)
                val kept = fact(app, "Al plays chess.", thread, subject = Subject.Relation(al.id))
                val mine = fact(app, "I visit Alice on Sunday.", thread)
                app.getBean(SessionService::class.java).close(session(app, thread))
                awaitSummary(app, thread).text shouldContain about.statement

                app.getBean(EraseService::class.java).eraseSubject(alice.id)

                facts.findByRelations(listOf(alice.id)).shouldBeEmpty()
                relations.find(alice.id).shouldBeNull()
                listOf(about, link).forEach { facts.findById(it.id).shouldBeNull() }
                listOf(kept, mine).forEach { facts.findById(it.id).shouldNotBeNull() }
                val rewritten = app.getBean(ThreadSummaryStore::class.java).find(thread.id).shouldNotBeNull()
                rewritten.madeFrom shouldContainExactlyInAnyOrder listOf(kept.id, mine.id)
                rewritten.text shouldNotContain about.statement
                rewritten.text shouldNotContain link.statement
            }
        }

        test("erasing the last Fact of a Thread leaves the Thread without a summary") {
            start(newDb()).use { app ->
                val thread = thread(app, "Garden")
                val only = fact(app, "I plant tulips.", thread)
                app.getBean(SessionService::class.java).close(session(app, thread))
                awaitSummary(app, thread)

                app.getBean(EraseService::class.java).erase(only.id)

                app.getBean(ThreadSummaryStore::class.java).find(thread.id).shouldBeNull()
                app.getBean(ThreadSummaryStore::class.java).pending().shouldBeEmpty()
            }
        }

        test("a Correct writes the summary made from the corrected Fact again, with the new wording") {
            start(newDb()).use { app ->
                val thread = thread(app, "Work")
                val misheard = fact(app, "I work at Rabobenk.", thread)
                app.getBean(SessionService::class.java).close(session(app, thread))
                awaitSummary(app, thread)

                extraction = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[{"fact":0,"statement":"I work at Rabobank."}]}"""
                val next = session(app, thread)
                app.getBean(SessionService::class.java).send(SendMessagesCommand(next, null, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:00:00Z"), "Rabobenk should be Rabobank"))))
                eventually(5.seconds) { app.getBean(ThreadSummaryStore::class.java).find(thread.id).shouldNotBeNull().text shouldContain "I work at Rabobank." }
                app.getBean(FactStore::class.java).findById(misheard.id).shouldNotBeNull().statement shouldBe "I work at Rabobank."
                app.getBean(ThreadSummaryStore::class.java).pending().shouldBeEmpty()
                app.getBean(ThreadSummaryStore::class.java).find(thread.id).shouldNotBeNull().text shouldNotContain "Rabobenk"
            }
        }

        test("the write after a close and a write the caller waits for run one at a time") {
            start(newDb()).use { app ->
                summaryMillis = 300
                val (house, work) = thread(app, "House move") to thread(app, "Work")
                fact(app, "We move in March.", house)
                fact(app, "I work at Acme.", work)

                app.getBean(SessionService::class.java).close(session(app, house))
                app.getBean(ThreadSummaryStore::class.java).markPending(listOf(work.id))
                app.getBean(ConsolidationService::class.java).writePendingSummaries()

                awaitSummary(app, house)
                awaitSummary(app, work)
                mostSummariesInFlight.get() shouldBe 1
            }
        }

        test("a summary the model could not write stays pending and is written at the next start") {
            val db = newDb()
            val thread =
                start(db).use { app ->
                    summaryStatus = 503
                    val thread = thread(app, "Travel")
                    fact(app, "I fly to Lisbon in May.", thread)
                    app.getBean(SessionService::class.java).close(session(app, thread))
                    eventually(5.seconds) { summaryRequests().size shouldBe 1 }
                    app.getBean(ThreadSummaryStore::class.java).pending() shouldContainExactly listOf(thread.id)
                    thread
                }

            summaryStatus = 200
            start(db).use { app ->
                app.getBean(ThreadSummaryStore::class.java).find(thread.id).shouldNotBeNull().text shouldContain "I fly to Lisbon in May."
                app.getBean(ThreadSummaryStore::class.java).pending().shouldBeEmpty()
            }
        }
    }

    private fun JsonNode.isSummary() = this["messages"][0]["content"].asString().startsWith(ThreadSummaryPrompts.INSTRUCTION_START)

    private fun summaryRequests() = requests.filter { it.isSummary() }

    private fun replyRequests() = requests.filter { !it.isSummary() && !it.has("response_format") }

    private suspend fun awaitSummary(app: ConfigurableApplicationContext, thread: Thread) =
        eventually(5.seconds) { app.getBean(ThreadSummaryStore::class.java).find(thread.id).shouldNotBeNull() }

    private fun thread(app: ConfigurableApplicationContext, name: String) =
        Thread(ThreadId.mint(), name).also(app.getBean(ThreadStore::class.java)::save)

    private fun fact(
        app: ConfigurableApplicationContext,
        statement: String,
        thread: Thread,
        validTo: Instant? = null,
        part: ModelPart? = null,
        subject: Subject = Subject.User,
        linkedTo: Relation? = null,
    ) =
        Fact(FactId.mint(), statement, subject, Provenance.ASSERTED, Instant.parse("2026-09-01T08:00:00Z"), validTo, thread.id, MessageId.mint(), null, part, linkedTo?.id)
            .also(app.getBean(FactStore::class.java)::save)

    /** An open Session whose last Extraction chose [thread]. */
    private fun session(app: ConfigurableApplicationContext, thread: Thread): SessionId {
        val sessions = app.getBean(SessionRepository::class.java)
        val id = sessions.open(Session(SessionId.mint(), Instant.parse("2026-09-20T07:00:00Z"), null, emptyList()))
        sessions.update(id) { it.copy(threadId = thread.id) }
        return id
    }

    private fun newDb(): Path = Files.createTempDirectory("consolidation").resolve("personal-assistant.sqlite")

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
