package community.flock.personalassistant.domain.model

import java.time.Instant
import java.util.UUID

@JvmInline
value class SessionId(val value: String) {
    companion object {
        fun mint() = SessionId(UUID.randomUUID().toString())
    }
}

@JvmInline
value class ClientGroupRef(val value: String)

data class Session(
    val id: SessionId,
    val openedAt: Instant,
    val clientGroupRef: ClientGroupRef?,
    val messages: List<Message>,
)
