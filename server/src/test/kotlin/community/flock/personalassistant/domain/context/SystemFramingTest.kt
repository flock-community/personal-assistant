package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.ints.shouldBeLessThanOrEqual
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import io.kotest.matchers.string.shouldStartWith
import java.time.Instant

class SystemFramingTest : FunSpec({
    val at = Instant.parse("2026-09-24T10:00:00Z")
    val question = UserMessage(MessageId.mint(), at, "When do we move?")
    val opening = AssistantMessage(MessageId.mint(), at, "Hi, I'm Milo.", emptyList())
    val estimate = TokenCounter { (it.length * 2 + 6) / 7 }
    val length = OnboardingLength(userMessages = 8, minutes = 15)
    val place = Place(location = "Mykonos", zone = "Europe/Athens")

    test("the System Framing names the assistant") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(question)), place, length)

        framing shouldStartWith "You are Milo, a personal assistant"
        framing shouldNotContain "{assistant name}"
    }

    test("an ordinary session gets no Onboarding instructions") {
        SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(question)), place, length) shouldNotContain "This is the user's first session"
    }

    test("a session the assistant opened gets the Onboarding instructions after the System Framing") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(opening, question)), place, length)

        framing shouldContain "**Language.**"
        framing.substringAfter("**Language.**") shouldContain "This is the user's first session"
    }

    test("the framing with the Onboarding instructions stays under the 850-token cap of ADR 0012") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(opening)), place, length)

        estimate.count(framing) shouldBeLessThanOrEqual 850
    }

    test("the Onboarding instructions carry the configured length and the session's start time") {
        val opened = Instant.parse("2026-09-24T13:00:00Z")
        val framing =
            SystemFraming.forSession(
                Session(SessionId.mint(), opened, null, listOf(opening)),
                place,
                length = OnboardingLength(userMessages = 6, minutes = 20),
            )

        framing shouldContain "After about 6 user messages or 20 minutes, open no new topics."
        framing shouldContain "This session started at 2026-09-24 16:00"
        framing shouldNotContain "{"
    }

    test("the framing states where the user is, from the configured place") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(question)), Place("Utrecht", "Europe/Amsterdam"), length)

        framing shouldContain "The user is in Utrecht."
        framing shouldNotContain "{"
    }

    test("the time is in the first current Message, so the cached prefix is the same at two turns at different times") {
        val session = Session(SessionId.mint(), at, null, listOf(opening, question))
        val budget = Budget(16_000, 2_000, 850, 800, 600, 800, 1_200, 800, 8, 8, 1_500, 2_000, 1_500)

        fun turnAt(now: String) =
            ContextAssembler.assemble(
                framing = SystemFraming.forSession(session, place, length),
                preferences = emptyList(),
                backstory = emptyList(),
                threads = MatchingThreads(null, emptyList(), emptyList()),
                recalled = emptyList(),
                history = listOf(opening),
                sessionState = null,
                current = listOf(question),
                budget = budget,
                tokens = estimate,
                time = SystemFraming.timeLine(Instant.parse(now), place),
            )

        val first = turnAt("2026-09-24T13:40:12Z")
        val second = turnAt("2026-09-24T15:05:00Z")

        second.system shouldBe first.system
        second.messages.dropLast(1) shouldBe first.messages.dropLast(1)
        first.messages.last().text shouldBe "Current time: 2026-09-24 16:40 (Europe/Athens)\n\nWhen do we move?"
        second.messages.last().text shouldStartWith "Current time: 2026-09-24 18:05 (Europe/Athens)"
    }
})
