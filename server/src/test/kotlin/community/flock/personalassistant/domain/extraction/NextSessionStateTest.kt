package community.flock.personalassistant.domain.extraction

import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import java.time.Instant

class NextSessionStateTest : FunSpec({
    val message = UserMessage(MessageId.mint(), Instant.parse("2026-09-25T08:00:00Z"), "Help me find a bike. It must cost  less than 800 euros, and no e-bikes.")
    val previous = SessionState("Find a bike", "English", listOf("no racing bikes", "before May"), listOf("A used bike is fine."), listOf("Which size?"))

    fun reply(
        intent: String = "",
        language: String = "",
        constraints: List<ExtractedConstraint> = emptyList(),
        retracted: List<Int> = emptyList(),
        decisions: List<String> = emptyList(),
        openQuestions: List<String> = emptyList(),
    ) = ExtractionReply("thread", intent, emptyList(), emptyList(), emptyList(), language, constraints, retracted, decisions, openQuestions)

    test("a new constraint is kept when its Message holds its words, ignoring case, spacing and a final stop") {
        val state = reply(constraints = listOf(ExtractedConstraint(0, " It must cost less than 800 Euros. "))).nextSessionState(previous, listOf(message))

        state.constraints shouldContainExactly listOf("no racing bikes", "before May", "It must cost less than 800 Euros.")
    }

    test("a constraint that is not in its Message, or names no Message of the batch, is dropped") {
        val state =
            reply(constraints = listOf(ExtractedConstraint(0, "Budget under 800 euros"), ExtractedConstraint(1, "no e-bikes"), ExtractedConstraint(0, " ")))
                .nextSessionState(previous, listOf(message))

        state.constraints shouldContainExactly previous.constraints
    }

    test("a curly apostrophe matches a straight one, both ways") {
        val typed = UserMessage(MessageId.mint(), message.authoredAt, "I don't fly anymore, so no flights. It can\u2019t take more than a day.")
        val state =
            reply(constraints = listOf(ExtractedConstraint(0, "I don\u2019t fly anymore"), ExtractedConstraint(0, "It can't take more than a day")))
                .nextSessionState(previous.copy(constraints = emptyList()), listOf(typed))

        state.constraints shouldContainExactly listOf("I don\u2019t fly anymore", "It can't take more than a day")
    }

    test("a constraint already current is not added twice") {
        val state = reply(constraints = listOf(ExtractedConstraint(0, "no e-bikes"), ExtractedConstraint(0, "No e-bikes"))).nextSessionState(previous.copy(constraints = listOf("No E-bikes")), listOf(message))

        state.constraints shouldContainExactly listOf("No E-bikes")
    }

    test("a retracted constraint leaves and is listed as removed; a number that names none is ignored") {
        val state = reply(retracted = listOf(0, 7)).nextSessionState(previous, listOf(message))

        state.constraints shouldContainExactly listOf("before May")
        state.removedConstraints shouldContainExactly listOf("no racing bikes")
    }

    test("the removals of earlier chunks come first; without them the last removals are gone") {
        reply(retracted = listOf(1)).nextSessionState(previous, listOf(message), carriedRemovals = listOf("no cars")).removedConstraints shouldContainExactly
            listOf("no cars", "before May")
        reply().nextSessionState(previous.copy(removedConstraints = listOf("no cars")), listOf(message)).removedConstraints.shouldBeEmpty()
    }

    test("a blank intent or language keeps the previous one; decisions and open questions are replaced, without blanks") {
        val state = reply(decisions = listOf(" I buy a used bike. ", ""), openQuestions = emptyList()).nextSessionState(previous, listOf(message))

        state.intent shouldBe "Find a bike"
        state.language shouldBe "English"
        state.decisions shouldContainExactly listOf("I buy a used bike.")
        state.openQuestions.shouldBeEmpty()
    }

    test("a new intent and language replace the previous ones") {
        val state = reply(intent = " Pick a bike ", language = "Dutch").nextSessionState(previous, listOf(message))

        state.intent shouldBe "Pick a bike"
        state.language shouldBe "Dutch"
    }
})
