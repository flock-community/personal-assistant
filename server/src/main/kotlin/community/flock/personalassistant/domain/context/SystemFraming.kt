package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Session
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** The soft length of an Onboarding Session (docs/spec/onboarding.md): after either, the assistant opens no new topics. */
data class OnboardingLength(val userMessages: Int, val minutes: Int)

/**
 * Part 1 of ADR 0012, loaded from repo resources. The caller passes it to [ContextAssembler]; the Onboarding
 * instructions are appended in the Onboarding Session (docs/spec/onboarding.md).
 *
 * The location is fixed for v0. The time comes from the caller's clock, so the framing changes every turn.
 */
object SystemFraming {
    const val ASSISTANT_NAME = "Milo"
    const val LOCATION = "Mykonos"
    val ZONE: ZoneId = ZoneId.of("Europe/Athens")

    private val clock = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm (VV)")
    private val standing = resource("framing/system-framing.md").replace("{assistant name}", ASSISTANT_NAME).replace("{location}", LOCATION)
    private val onboardingInstructions = resource("framing/onboarding-instructions.md")

    fun forSession(session: Session, now: Instant, length: OnboardingLength): String {
        val dated = standing.replace("{now}", clock.format(now.atZone(ZONE)))
        if (!session.isOnboarding) return dated
        val instructions =
            onboardingInstructions
                .replace("{started}", clock.format(session.openedAt.atZone(ZONE)))
                .replace("{user messages}", length.userMessages.toString())
                .replace("{minutes}", length.minutes.toString())
        return dated + "\n" + instructions
    }

    private fun resource(path: String): String =
        checkNotNull(SystemFraming::class.java.classLoader.getResourceAsStream(path)) { "missing resource $path" }
            .bufferedReader()
            .use { it.readText() }
}
