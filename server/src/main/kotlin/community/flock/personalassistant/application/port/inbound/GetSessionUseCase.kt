package community.flock.personalassistant.application.port.inbound

import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId

interface GetSessionUseCase {
    fun get(id: SessionId): Session?
}
