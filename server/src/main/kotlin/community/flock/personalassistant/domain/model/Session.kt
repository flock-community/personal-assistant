package community.flock.personalassistant.domain.model

import java.time.Instant
import java.util.UUID

@JvmInline
value class SessionId(val value: String) {
    companion object {
        fun mint() = SessionId(UUID.randomUUID().toString())
    }
}

@JvmInline
value class ClientGroupRef(val value: String)

data class Session(
    val id: SessionId,
    val openedAt: Instant,
    val clientGroupRef: ClientGroupRef?,
    val messages: List<Message>,
    val threadId: ThreadId? = null,
    val closedAt: Instant? = null,
    /** The name the first Extraction gave the Session. */
    val title: String? = null,
) {
    val isClosed get() = closedAt != null

    /** The Onboarding Session is the one the assistant opened: its first Message is the opening Message. */
    val isOnboarding: Boolean get() = messages.firstOrNull() is AssistantMessage
}
