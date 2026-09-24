package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Session
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter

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

    fun forSession(session: Session, now: Instant): String {
        val dated = standing.replace("{now}", clock.format(now.atZone(ZONE)))
        return if (session.isOnboarding) dated + "\n" + onboardingInstructions else dated
    }

    private fun resource(path: String): String =
        checkNotNull(SystemFraming::class.java.classLoader.getResourceAsStream(path)) { "missing resource $path" }
            .bufferedReader()
            .use { it.readText() }
}
