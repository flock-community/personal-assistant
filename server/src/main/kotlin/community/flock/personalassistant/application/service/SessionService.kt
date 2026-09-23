package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.inbound.GetSessionUseCase
import community.flock.personalassistant.application.port.inbound.SendMessagesCommand
import community.flock.personalassistant.application.port.inbound.SendMessagesResult
import community.flock.personalassistant.application.port.inbound.SendMessagesUseCase
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.stereotype.Service
import java.time.Instant

@Service
class SessionService(
    private val sessions: SessionRepository,
    private val replyService: ReplyService,
) : SendMessagesUseCase,
    GetSessionUseCase {
    override fun get(id: SessionId): Session? = sessions.find(id)

    override fun send(command: SendMessagesCommand): SendMessagesResult {
        val sessionId =
            command.sessionId?.also { if (!sessions.exists(it)) return SendMessagesResult.UnknownSession(it) }
                ?: command.clientGroupRef?.let(sessions::findId)
                ?: open(command)

        val known = sessions.knownMessageIds(command.messages.map { it.id })
        val new = command.messages.filterNot { it.id in known }
        sessions.append(sessionId, new)
        if (new.isNotEmpty()) replyService.replyTo(sessionId, new)

        return SendMessagesResult.Accepted(sessionId, command.messages.map { it.id })
    }

    private fun open(command: SendMessagesCommand): SessionId {
        val openedAt = (command.messages.map { it.authoredAt } + Instant.now()).min()
        val session = Session(SessionId.mint(), openedAt, command.clientGroupRef, emptyList())
        sessions.open(session)
        return session.id
    }
}
