package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage

data class Context(val messages: List<Message>)

// ponytail: passes the batch through unchanged; ADR 0009 assembly (history, memory) comes later.
object ContextAssembler {
    fun assemble(batch: List<UserMessage>) = Context(batch)
}
