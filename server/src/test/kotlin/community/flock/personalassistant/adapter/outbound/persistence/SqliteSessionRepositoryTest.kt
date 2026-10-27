package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.ListedSession
import community.flock.personalassistant.application.port.outbound.PendingExtraction
import community.flock.personalassistant.domain.connector.ToolCall
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContain
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import java.time.Instant
import java.util.UUID

@SpringBootTest(properties = ["omlx.model=test-model"])
class SqliteSessionRepositoryTest : FunSpec() {
    @Autowired
    private lateinit var repository: SqliteSessionRepository

    @Autowired
    private lateinit var threads: SqliteThreadStore

    init {
        extensions(SpringExtension())

        test("an unknown session is not found") {
            repository.find(SessionId.mint()).shouldBeNull()
        }

        test("stores a session and its messages in append order") {
            val id = repository.open(session())
            val question = UserMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:00.123456Z"), "When do we move?")
            val reply = AssistantMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:05Z"), "In March.", listOf(question.id))

            repository.append(id, listOf(question))
            repository.append(id, listOf(reply))

            repository.find(id)!!.messages shouldBe listOf(question, reply)
        }

        test("stores the thread, title and close time, and the recalled Fact ids of a reply") {
            val thread = Thread(ThreadId.mint(), "move ${UUID.randomUUID()}").also(threads::save)
            val id = repository.open(session())
            val question = UserMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:00Z"), "When do we move?")
            val reply = AssistantMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:05Z"), "In March.", listOf(question.id), listOf(FactId.mint()))
            repository.append(id, listOf(question, reply))
            val closedAt = Instant.parse("2026-09-16T10:30:00Z")

            val updated = repository.update(id) { it.copy(threadId = thread.id, closedAt = closedAt, title = "Moving house") }

            repository.find(id) shouldBe updated
            updated!!.messages shouldBe listOf(question, reply)
            updated.closedAt shouldBe closedAt
            updated.title shouldBe "Moving house"
            repository.all().map { it.id } shouldContain id
            repository.update(SessionId.mint()) { it }.shouldBeNull()
        }

        test("a pending Extraction counts the chunks of a long input whose Extraction ran") {
            val id = repository.open(session())
            val question = UserMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:00Z"), "A long story")
            val reply = AssistantMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:05Z"), "Go on.", listOf(question.id))
            repository.append(id, listOf(question))
            repository.appendReply(id, reply)

            repository.chunkExtracted(reply.id)
            repository.chunkExtracted(reply.id)

            repository.pendingExtractions().single { it.replyId == reply.id } shouldBe PendingExtraction(id, reply.id, chunksDone = 2)
            repository.extractionDone(reply.id)
            repository.pendingExtractions().none { it.replyId == reply.id } shouldBe true
        }

        test("a second session with the same clientGroupRef returns the first session") {
            val ref = ClientGroupRef(UUID.randomUUID().toString())
            val first = repository.open(session(ref))

            repository.open(session(ref)) shouldBe first
        }

        test("appends only messages whose id is not stored yet") {
            val id = repository.open(session())
            val message = UserMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:00Z"), "Hello")
            val other = UserMessage(MessageId.mint(), Instant.parse("2026-09-16T10:01:00Z"), "Again")

            repository.append(id, listOf(message)) shouldBe listOf(message)
            repository.append(id, listOf(message, other)) shouldBe listOf(other)
        }

        test("lists the sessions with a message from the user, newest first, without their messages") {
            val older = repository.open(Session(SessionId.mint(), Instant.parse("2099-03-01T10:00:00Z"), null, emptyList()))
            val newer = repository.open(Session(SessionId.mint(), Instant.parse("2099-03-02T10:00:00Z"), null, emptyList()))
            val onboarding = repository.open(Session(SessionId.mint(), Instant.parse("2099-03-03T10:00:00Z"), null, emptyList()))
            repository.append(older, listOf(UserMessage(MessageId.mint(), Instant.parse("2099-03-01T10:00:00Z"), "Plan the garden")))
            repository.update(older) { it.copy(title = "Planning the garden") }
            repository.append(newer, listOf(UserMessage(MessageId.mint(), Instant.parse("2099-03-02T10:00:00Z"), "Choose a bike")))
            repository.append(onboarding, listOf(AssistantMessage(MessageId.mint(), Instant.parse("2099-03-03T10:00:00Z"), "Hi", emptyList())))

            val listed = repository.listed().filter { it.id in listOf(older, newer, onboarding) }

            listed shouldBe
                listOf(
                    ListedSession(newer, Instant.parse("2099-03-02T10:00:00Z"), null, null, null),
                    ListedSession(older, Instant.parse("2099-03-01T10:00:00Z"), null, null, "Planning the garden"),
                )
        }

        test("the exchanges of a turn are stored with its reply, in order, and read by reply; Erase blanks the matching one") {
            val id = repository.open(session())
            val question = UserMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:00Z"), "Any mail?")
            val reply = AssistantMessage(MessageId.mint(), Instant.parse("2026-09-16T10:00:05Z"), "One mail.", listOf(question.id))
            val search = ToolExchange(ToolCall("call_1", "gmail_search_messages", """{"query":"invoice"}"""), "found INV-0001", connectorContent = true)
            val refused = ToolExchange(ToolCall("call_2", "gmail_nope", "{}"), "Nothing was sent.")
            repository.append(id, listOf(question))

            repository.appendReply(id, reply, listOf(search, refused))

            val stored = repository.exchanges(id).getValue(reply.id)
            stored.map { it.exchange } shouldBe listOf(search, refused)
            stored.map { it.text } shouldBe listOf("found INV-0001", "Nothing was sent.")
            repository.find(id)!!.messages shouldBe listOf(question, reply)

            repository.eraseExchangeContent(reply.id, "gmail_search_messages", """{"query":"invoice"}""")

            repository.exchanges(id).getValue(reply.id).map { it.exchange } shouldBe
                listOf(ToolExchange(ToolCall("call_1", "gmail_search_messages", "{}"), "", connectorContent = false), refused)
        }

        test("appends nothing to an unknown session") {
            val message = UserMessage(MessageId.mint(), Instant.now(), "Hello")

            repository.append(SessionId.mint(), listOf(message)).shouldBeEmpty()
        }
    }

    private fun session(ref: ClientGroupRef? = null) =
        Session(SessionId.mint(), Instant.parse("2026-09-16T09:59:00Z"), ref, emptyList())
}
