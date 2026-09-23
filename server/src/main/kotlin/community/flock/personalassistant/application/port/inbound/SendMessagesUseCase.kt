package community.flock.personalassistant.application.port.inbound

import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage

interface SendMessagesUseCase {
    fun send(command: SendMessagesCommand): SendMessagesResult
}

data class SendMessagesCommand(
    val sessionId: SessionId?,
    val clientGroupRef: ClientGroupRef?,
    val messages: List<UserMessage>,
)

sealed interface SendMessagesResult {
    data class Accepted(val sessionId: SessionId, val accepted: List<MessageId>) : SendMessagesResult

    data class UnknownSession(val sessionId: SessionId) : SendMessagesResult
}
