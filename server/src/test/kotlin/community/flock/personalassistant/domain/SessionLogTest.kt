package community.flock.personalassistant.domain

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.notebook.SessionLog
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import java.time.Instant

class SessionLogTest : FunSpec({
    fun at(day: Int) = Instant.parse("2026-09-%02dT08:00:00Z".format(day))

    fun fact(message: UserMessage, statement: String, provenance: Provenance = Provenance.ASSERTED, validTo: Instant? = null) =
        Fact(FactId.mint(), statement, Subject.User, provenance, message.authoredAt, validTo, null, message.id, null)

    test("renders sessions newest first with their asserted and confirmed facts, and marks superseded ones") {
        val move = Thread(ThreadId.mint(), "House move")
        val first = UserMessage(MessageId.mint(), at(16), "March")
        val second = UserMessage(MessageId.mint(), at(23), "April")
        val a = Session(SessionId("a"), at(16), null, listOf(first), move.id, closedAt = at(16).plusSeconds(1800))
        val b = Session(SessionId("b"), at(23), null, listOf(second))

        val page =
            SessionLog.render(
                listOf(a, b),
                listOf(
                    fact(first, "The move is planned for March.", validTo = at(23)),
                    fact(first, "The user dreads moving.", Provenance.INFERRED),
                    fact(second, "The move is planned for April.", Provenance.CONFIRMED),
                ),
                mapOf(move.id to move),
            )

        page shouldBe
            """
            # Session log

            ## 2026-09-23 · No thread

            Opened 2026-09-23 08:00.

            - 2026-09-23: The move is planned for April.

            ## 2026-09-16 · House move

            Opened 2026-09-16 08:00, closed 2026-09-16 08:30.

            - 2026-09-16: The move is planned for March. (superseded 2026-09-23)

            """.trimIndent()
    }
})
