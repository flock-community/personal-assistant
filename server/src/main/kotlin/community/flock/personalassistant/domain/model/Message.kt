package community.flock.personalassistant.domain.model

import community.flock.personalassistant.domain.connector.ToolExchange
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

/**
 * A Connector call and its result, stored with the Session and kept in part 5 before the reply it led to (ADR 0021).
 * [text] is the stored result, so Context Assembly budgets it like any Message. A Session does not list these:
 * they are read apart and put in front of their reply when the history is assembled.
 */
data class ConnectorExchangeMessage(
    override val id: MessageId,
    override val authoredAt: Instant,
    val exchange: ToolExchange,
) : Message {
    override val text: String get() = exchange.result
}
