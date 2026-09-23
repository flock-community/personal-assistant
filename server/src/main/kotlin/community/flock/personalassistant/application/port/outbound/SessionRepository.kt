package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId

interface SessionRepository {
    fun find(id: SessionId): Session?

    fun exists(id: SessionId): Boolean

    fun findId(clientGroupRef: ClientGroupRef): SessionId?

    fun open(session: Session)

    fun knownMessageIds(ids: List<MessageId>): Set<MessageId>

    fun append(sessionId: SessionId, messages: List<Message>)
}
