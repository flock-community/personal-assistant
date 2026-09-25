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

/** A page the user reads outside a Session. */
sealed interface Page {
    data object Notebook : Page

    data class Audit(val title: String) : Page
}

data class Session(
    val id: SessionId,
    val openedAt: Instant,
    val clientGroupRef: ClientGroupRef?,
    val messages: List<Message>,
    val threadId: ThreadId? = null,
    // What the user wants now, as the last extraction pass stated it (ADR 0012 session state).
    val intent: String? = null,
    val closedAt: Instant? = null,
    // The page the user sent the first batch from. Its replies are given the page (docs/spec/context-assembly.md).
    val page: Page? = null,
) {
    val isClosed get() = closedAt != null

    /** The Onboarding Session is the one the assistant opened: its first Message is the opening Message. */
    val isOnboarding: Boolean get() = messages.firstOrNull() is AssistantMessage
}
