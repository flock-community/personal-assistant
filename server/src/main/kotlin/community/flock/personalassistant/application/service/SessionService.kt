package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.inbound.SendMessagesCommand
import community.flock.personalassistant.application.port.inbound.SendMessagesResult
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.stereotype.Service
import java.time.Instant

@Service
class SessionService(
    private val sessions: SessionRepository,
    private val replyService: ReplyService,
) {
    fun get(id: SessionId): Session? = sessions.find(id)

    fun send(command: SendMessagesCommand): SendMessagesResult {
        val sessionId =
            command.sessionId?.also { if (sessions.find(it) == null) return SendMessagesResult.UnknownSession(it) }
                ?: open(command)

        val new = sessions.append(sessionId, command.messages)
        if (new.isNotEmpty()) replyService.replyTo(sessionId, new)

        return SendMessagesResult.Accepted(sessionId, command.messages.map { it.id })
    }

    private fun open(command: SendMessagesCommand): SessionId {
        val openedAt = (command.messages.map { it.authoredAt } + Instant.now()).min()
        return sessions.open(Session(SessionId.mint(), openedAt, command.clientGroupRef, emptyList()))
    }
}
