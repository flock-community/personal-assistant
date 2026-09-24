package community.flock.personalassistant.domain.model

import java.util.UUID

@JvmInline
value class ThreadId(val value: UUID) {
    companion object {
        fun mint() = ThreadId(UUID.randomUUID())
    }
}

data class Thread(
    val id: ThreadId,
    val name: String,
)
