package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldBeEmpty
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

        test("appends nothing to an unknown session") {
            val message = UserMessage(MessageId.mint(), Instant.now(), "Hello")

            repository.append(SessionId.mint(), listOf(message)).shouldBeEmpty()
        }
    }

    private fun session(ref: ClientGroupRef? = null) =
        Session(SessionId.mint(), Instant.parse("2026-09-16T09:59:00Z"), ref, emptyList())
}
