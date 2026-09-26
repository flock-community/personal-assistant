package community.flock.personalassistant.domain.extraction

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContainExactly
import java.time.Instant

class ExtractionPlanTest : FunSpec({
    val at = Instant.parse("2026-09-25T08:00:00Z")
    val first = UserMessage(MessageId.mint(), at, "one")
    val second = UserMessage(MessageId.mint(), at.plusSeconds(60), "two")
    val known = listOf(fact("I bike to work."), fact("I work at Akme."))

    fun reply(
        statements: List<ExtractedStatement> = emptyList(),
        supersedes: List<Int> = emptyList(),
        corrects: List<Correction> = emptyList(),
    ) = ExtractionReply("thread", "intent", statements, supersedes, corrects)

    test("a Statement is paired with the Message its number names, trimmed") {
        val plan = reply(statements = listOf(ExtractedStatement(1, " I bought a canoe. "))).plan(listOf(first, second), known)

        plan.save shouldContainExactly listOf(second to ExtractedStatement(1, "I bought a canoe."))
    }

    test("a Statement keeps its preference mark") {
        val plan = reply(statements = listOf(ExtractedStatement(0, "I usually speak Dutch.", preference = true))).plan(listOf(first), known)

        plan.save shouldContainExactly listOf(first to ExtractedStatement(0, "I usually speak Dutch.", preference = true))
    }

    test("a Statement's text passes through in the language it was written, never translated") {
        val plan =
            reply(statements = listOf(ExtractedStatement(0, "Ik wil voortaan Jules genoemd worden.", preference = true), ExtractedStatement(1, "I bike to work.")))
                .plan(listOf(first, second), known)

        plan.save.map { it.second.text } shouldContainExactly listOf("Ik wil voortaan Jules genoemd worden.", "I bike to work.")
    }

    test("a Statement with a blank text or a number outside the batch is dropped") {
        val plan = reply(statements = listOf(ExtractedStatement(0, " "), ExtractedStatement(2, "I bought a canoe."))).plan(listOf(first, second), known)

        plan.save.shouldBeEmpty()
    }

    test("supersedes and corrects name known Facts by number; unknown numbers and blank corrections are dropped") {
        val plan =
            reply(supersedes = listOf(0, 0, 5), corrects = listOf(Correction(1, "I work at Acme."), Correction(7, "x"), Correction(0, " ")))
                .plan(listOf(first), known)

        plan.supersede shouldContainExactly listOf(known[0])
        plan.correct shouldContainExactly listOf(known[1] to "I work at Acme.")
    }

    test("a Fact both corrected and superseded is only corrected, so a current Fact remains") {
        val plan = reply(supersedes = listOf(1), corrects = listOf(Correction(1, "I work at Acme."))).plan(listOf(first), known)

        plan.supersede.shouldBeEmpty()
        plan.correct shouldContainExactly listOf(known[1] to "I work at Acme.")
    }
})

private fun fact(statement: String) =
    Fact(FactId.mint(), statement, Subject.User, Provenance.ASSERTED, Instant.EPOCH, null, null, MessageId.mint(), null)
