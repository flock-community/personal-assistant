package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Thread

interface ThreadStore {
    fun all(): List<Thread>

    fun save(thread: Thread)
}
