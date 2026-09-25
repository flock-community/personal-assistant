package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Session
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** The soft length of an Onboarding Session (docs/spec/onboarding.md): after either, the assistant opens no new topics. */
data class OnboardingLength(val userMessages: Int, val minutes: Int)

/**
 * Where the user is (ADR 0018): the place name for the framing and the time zone for the time line. Configuration for
 * v0. An unknown [zone] fails at startup, when the configuration is bound.
 */
data class Place(val location: String, val zone: String) {
    val zoneId: ZoneId = ZoneId.of(zone)
}

/**
 * Part 1 of ADR 0012, loaded from repo resources. The caller passes it to [ContextAssembler]; the Onboarding
 * instructions are appended in the Onboarding Session (docs/spec/onboarding.md), the braindump instructions in
 * every other Session (PER-70).
 *
 * The framing holds no value that changes between turns, so it stays the same between turns (ADR 0018). The current
 * time goes at the start of the first current Message, from [timeLine].
 */
object SystemFraming {
    const val ASSISTANT_NAME = "Milo"

    /** Leads a current Message the user sent with braindump mode on. The framing says what it means. */
    const val BRAINDUMP_LINE = "Braindump mode: on"

    private val clock = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm (VV)")
    private val standing = resource("framing/system-framing.md").replace("{assistant name}", ASSISTANT_NAME)
    private val onboardingInstructions = resource("framing/onboarding-instructions.md")
    private val braindumpInstructions = resource("framing/braindump-instructions.md").replace("{braindump line}", BRAINDUMP_LINE)

    fun forSession(session: Session, place: Place, length: OnboardingLength): String {
        val framing = standing.replace("{location}", place.location)
        // Onboarding leaves no room under the framing cap of ADR 0012 for the braindump instructions.
        if (!session.isOnboarding) return framing + "\n" + braindumpInstructions
        val instructions =
            onboardingInstructions
                .replace("{started}", clock.format(session.openedAt.atZone(place.zoneId)))
                .replace("{user messages}", length.userMessages.toString())
                .replace("{minutes}", length.minutes.toString())
        return framing + "\n" + instructions
    }

    /** The line with the current time at the start of the first current Message (ADR 0018). */
    fun timeLine(now: Instant, place: Place): String = "Current time: ${clock.format(now.atZone(place.zoneId))}"

    private fun resource(path: String): String =
        checkNotNull(SystemFraming::class.java.classLoader.getResourceAsStream(path)) { "missing resource $path" }
            .bufferedReader()
            .use { it.readText() }
}
