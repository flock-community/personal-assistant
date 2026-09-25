package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.SessionId

interface SessionStateStore {
    /** The session state the last Extraction of the Session wrote, or null before the first one. */
    fun find(sessionId: SessionId): SessionState?

    /** Replaces the session state of the Session. */
    fun save(sessionId: SessionId, state: SessionState)
}
