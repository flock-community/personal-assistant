package community.flock.personalassistant.adapter.outbound.memory

import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.stereotype.Repository

@Repository
class InMemorySessionRepository : SessionRepository {
    private val sessions = mutableMapOf<SessionId, Session>()

    @Synchronized
    override fun find(id: SessionId) = sessions[id]

    @Synchronized
    override fun exists(id: SessionId) = id in sessions

    @Synchronized
    override fun findId(clientGroupRef: ClientGroupRef) = sessions.values.find { it.clientGroupRef == clientGroupRef }?.id

    @Synchronized
    override fun open(session: Session) {
        sessions[session.id] = session
    }

    @Synchronized
    override fun knownMessageIds(ids: List<MessageId>) =
        sessions.values.flatMap { it.messages }.map { it.id }.filter { it in ids }.toSet()

    @Synchronized
    override fun append(sessionId: SessionId, messages: List<Message>) {
        sessions.computeIfPresent(sessionId) { _, session -> session.copy(messages = session.messages + messages) }
    }
}
