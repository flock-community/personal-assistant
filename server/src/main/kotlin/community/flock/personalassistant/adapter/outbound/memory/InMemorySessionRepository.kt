package community.flock.personalassistant.adapter.outbound.memory

import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.stereotype.Repository
import java.util.concurrent.ConcurrentHashMap

@Repository
class InMemorySessionRepository : SessionRepository {
    private val sessions = ConcurrentHashMap<SessionId, Session>()
    private val sessionIdsByClientGroupRef = ConcurrentHashMap<ClientGroupRef, SessionId>()
    private val messageIds = ConcurrentHashMap.newKeySet<MessageId>()

    override fun find(id: SessionId) = sessions[id]

    override fun all() = sessions.values.toList()

    override fun update(id: SessionId, change: (Session) -> Session): Session? = sessions.computeIfPresent(id) { _, session -> change(session) }

    override fun open(session: Session): SessionId {
        val ref = session.clientGroupRef ?: return session.id.also { sessions[it] = session }
        return sessionIdsByClientGroupRef.computeIfAbsent(ref) { session.id.also { sessions[it] = session } }
    }

    override fun <M : Message> append(sessionId: SessionId, messages: List<M>): List<M> {
        val new = messages.filter { messageIds.add(it.id) }
        sessions.computeIfPresent(sessionId) { _, session -> session.copy(messages = session.messages + new) }
        return new
    }
}
