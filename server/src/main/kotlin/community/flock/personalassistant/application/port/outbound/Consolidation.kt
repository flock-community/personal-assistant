package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Session

/** A background pass over a closed Session that forms Inferences. Slice 1 has no implementation. */
interface Consolidation {
    fun consolidate(session: Session)
}
