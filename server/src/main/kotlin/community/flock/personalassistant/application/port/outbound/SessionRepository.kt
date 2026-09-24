package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId

interface SessionRepository {
    fun find(id: SessionId): Session?

    /** Stores the session, unless a session with the same clientGroupRef exists. Returns the id of the stored session. */
    fun open(session: Session): SessionId

    /** Appends the messages whose id is not stored yet. Returns the appended messages. */
    fun all(): List<Session>

    /** Replaces the stored session with [change] applied to it. Returns the new session, or null when the id is unknown. */
    fun update(id: SessionId, change: (Session) -> Session): Session?

    fun <M : Message> append(sessionId: SessionId, messages: List<M>): List<M>
}
