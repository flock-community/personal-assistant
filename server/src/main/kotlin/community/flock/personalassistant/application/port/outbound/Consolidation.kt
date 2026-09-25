package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Session

/** A background pass over a closed Session. It writes the Thread summaries of the Session's Threads; forming Inferences is a later slice. */
interface Consolidation {
    fun consolidate(session: Session)
}
