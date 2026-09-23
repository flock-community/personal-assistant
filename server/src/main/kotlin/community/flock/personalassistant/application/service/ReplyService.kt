package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.context.ContextAssembler
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import org.springframework.scheduling.annotation.Async
import org.springframework.stereotype.Service
import java.time.Instant

@Service
class ReplyService(
    private val sessions: SessionRepository,
    private val model: ModelGateway,
) {
    @Async
    fun replyTo(sessionId: SessionId, batch: List<UserMessage>) {
        val text = model.reply(ContextAssembler.assemble(batch))
        val reply = AssistantMessage(MessageId.mint(), Instant.now(), text, batch.map { it.id })
        sessions.append(sessionId, listOf(reply))
    }
}
