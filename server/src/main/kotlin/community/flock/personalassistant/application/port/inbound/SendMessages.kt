package community.flock.personalassistant.application.port.inbound

import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Page
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage

data class SendMessagesCommand(
    val sessionId: SessionId?,
    val clientGroupRef: ClientGroupRef?,
    val messages: List<UserMessage>,
    /** Read only when the batch mints its Session. */
    val page: Page? = null,
)

sealed interface SendMessagesResult {
    data class Accepted(val sessionId: SessionId, val accepted: List<MessageId>) : SendMessagesResult

    data class UnknownSession(val sessionId: SessionId) : SendMessagesResult

    data class ClosedSession(val sessionId: SessionId) : SendMessagesResult
}
