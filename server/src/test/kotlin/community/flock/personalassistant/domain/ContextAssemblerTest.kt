package community.flock.personalassistant.domain

import community.flock.personalassistant.domain.context.ContextAssembler
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import java.time.Instant

class ContextAssemblerTest : FunSpec({
    val now = UserMessage(MessageId.mint(), Instant.parse("2026-09-23T08:00:00Z"), "Back to the move")
    val fact =
        Fact(FactId.mint(), "The move is planned for March.", Subject.User, Provenance.ASSERTED, Instant.parse("2026-09-16T08:00:00Z"), null, null, MessageId.mint(), null)

    test("recalled Facts are dated records, and the intent is restated") {
        val context = ContextAssembler.assemble(Thread(ThreadId.mint(), "House move"), listOf(fact), "Decide the date", emptyList(), listOf(now))

        context.system shouldContain "Today is 2026-09-23."
        context.system shouldContain "Active thread: House move"
        context.system shouldContain "2026-09-16 · asserted · The move is planned for March."
        context.system shouldContain "What the user wants now: Decide the date"
        context.system shouldNotContain "you concluded"
        context.messages shouldBe listOf(now)
    }

    test("without recall, thread or intent the system part is the framing and the date") {
        val context = ContextAssembler.assemble(null, emptyList(), null, emptyList(), listOf(now))

        context.system shouldNotContain "one per line"
        context.system shouldNotContain "Active thread"
    }
})
