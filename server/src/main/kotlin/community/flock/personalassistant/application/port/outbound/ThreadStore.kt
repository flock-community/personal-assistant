package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId

interface ThreadStore {
    fun all(): List<Thread>

    fun find(id: ThreadId): Thread?

    /** Stores the thread, unless a thread with the same name, ignoring case, exists. */
    fun save(thread: Thread)
}
