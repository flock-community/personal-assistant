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
) : Message

data class AssistantMessage(
    override val id: MessageId,
    override val authoredAt: Instant,
    override val text: String,
    val answers: List<MessageId>,
) : Message
