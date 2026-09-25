package community.flock.personalassistant.domain.model

import java.time.Instant
import java.util.UUID

@JvmInline
value class MessageId(val value: UUID) {
    companion object {
        fun mint() = MessageId(UUID.randomUUID())
    }
}

sealed interface Message {
    val id: MessageId
    val authoredAt: Instant
    val text: String
}

data class UserMessage(
    override val id: MessageId,
    override val authoredAt: Instant,
    override val text: String,
    /** The user switched braindump mode on for this Message. */
    val braindump: Boolean = false,
) : Message

data class AssistantMessage(
    override val id: MessageId,
    override val authoredAt: Instant,
    override val text: String,
    val answers: List<MessageId>,
    // The earlier Facts that were in the model input for this reply, so the user can see what was used.
    // Ids, not copies, so an erased Fact leaves nothing behind here (ADR 0001).
    val recalled: List<FactId> = emptyList(),
) : Message
