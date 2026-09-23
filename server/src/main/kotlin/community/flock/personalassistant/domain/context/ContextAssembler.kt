package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage

data class Context(val messages: List<Message>)

object ContextAssembler {
    fun assemble(batch: List<UserMessage>) = Context(batch)
}
