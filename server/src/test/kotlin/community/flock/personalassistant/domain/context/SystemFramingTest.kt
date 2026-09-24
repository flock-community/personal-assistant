package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.ints.shouldBeLessThanOrEqual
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

    test("the System Framing names the assistant") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(question)), at, length)

        framing shouldStartWith "You are Milo, a personal assistant"
        framing shouldNotContain "{assistant name}"
    }

    test("an ordinary session gets no Onboarding instructions") {
        SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(question)), at, length) shouldNotContain "This is the user's first session"
    }

    test("a session the assistant opened gets the Onboarding instructions after the System Framing") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(opening, question)), at, length)

        framing shouldContain "**Language.**"
        framing.substringAfter("**Language.**") shouldContain "This is the user's first session"
    }

    test("the framing with the Onboarding instructions stays under the 800-token cap of ADR 0012") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(opening)), at, length)

        estimate.count(framing) shouldBeLessThanOrEqual 800
    }

    test("the Onboarding instructions carry the configured length and the session's start time") {
        val opened = Instant.parse("2026-09-24T13:00:00Z")
        val framing =
            SystemFraming.forSession(
                Session(SessionId.mint(), opened, null, listOf(opening)),
                now = Instant.parse("2026-09-24T13:40:12Z"),
                length = OnboardingLength(userMessages = 6, minutes = 20),
            )

        framing shouldContain "After about 6 user messages or 20 minutes, open no new topics."
        framing shouldContain "This session started at 2026-09-24 16:00"
        framing shouldNotContain "{"
    }

    test("the framing states where the user is and the time in that place, from the given instant") {
        val framing = SystemFraming.forSession(Session(SessionId.mint(), at, null, listOf(question)), Instant.parse("2026-09-24T13:40:12Z"), length)

        framing shouldContain "Mykonos"
        framing shouldContain "2026-09-24 16:40"
    }
})
