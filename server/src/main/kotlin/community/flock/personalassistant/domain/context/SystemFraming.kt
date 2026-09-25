package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Session
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** The soft length of an Onboarding Session (docs/spec/onboarding.md): after either, the assistant opens no new topics. */
data class OnboardingLength(val userMessages: Int, val minutes: Int)

/** Where the user is (ADR 0018): the place name for the framing and the time zone for the time line. Configuration for v0. */
data class Place(val location: String, val zone: String)

/**
 * Part 1 of ADR 0012, loaded from repo resources. The caller passes it to [ContextAssembler]; the Onboarding
 * instructions are appended in the Onboarding Session (docs/spec/onboarding.md).
 *
 * The framing holds no value that changes between turns, so the cached prefix survives (ADR 0018). The current time
 * goes in the current Message, from [time].
 */
object SystemFraming {
    const val ASSISTANT_NAME = "Milo"

    private val clock = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm (VV)")
    private val standing = resource("framing/system-framing.md").replace("{assistant name}", ASSISTANT_NAME)
    private val onboardingInstructions = resource("framing/onboarding-instructions.md")

    fun forSession(session: Session, place: Place, length: OnboardingLength): String {
        val framing = standing.replace("{location}", place.location)
        if (!session.isOnboarding) return framing
        val instructions =
            onboardingInstructions
                .replace("{started}", clock.format(session.openedAt.atZone(ZoneId.of(place.zone))))
                .replace("{user messages}", length.userMessages.toString())
                .replace("{minutes}", length.minutes.toString())
        return framing + "\n" + instructions
    }

    /** The time line at the start of the current Message (ADR 0018). */
    fun time(now: Instant, place: Place): String = "Current time: ${clock.format(now.atZone(ZoneId.of(place.zone)))}"

    private fun resource(path: String): String =
        checkNotNull(SystemFraming::class.java.classLoader.getResourceAsStream(path)) { "missing resource $path" }
            .bufferedReader()
            .use { it.readText() }
}
