package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.inbound.SendMessagesCommand
import community.flock.personalassistant.application.port.inbound.SendMessagesResult
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.notebook.SessionLog
import org.springframework.stereotype.Service
import java.time.Instant
import java.time.temporal.ChronoUnit

@Service
class SessionService(
    private val sessions: SessionRepository,
    private val replyService: ReplyService,
    private val facts: FactStore,
    private val threads: ThreadStore,
) {
    fun get(id: SessionId): Session? = sessions.find(id)

    /** The Facts that the replies of the session were given. An erased Fact is absent. */
    fun recalledFacts(session: Session): Map<FactId, Fact> =
        session.messages.filterIsInstance<AssistantMessage>().flatMap { it.recalled }.distinct()
            .mapNotNull(facts::findById).associateBy { it.id }

    fun send(command: SendMessagesCommand): SendMessagesResult {
        val sessionId =
            command.sessionId?.also { if (sessions.find(it) == null) return SendMessagesResult.UnknownSession(it) }
                ?: open(command)
        if (sessions.find(sessionId)?.isClosed == true) return SendMessagesResult.ClosedSession(sessionId)

        val new = sessions.append(sessionId, command.messages)
        if (new.isNotEmpty()) replyService.replyTo(sessionId, new)

        return SendMessagesResult.Accepted(sessionId, command.messages.map { it.id })
    }

    /** ADR 0011: only the user closes a Session. Closing twice keeps the first close time. */
    fun close(id: SessionId): Session? = sessions.update(id) { it.copy(closedAt = it.closedAt ?: Instant.now().truncatedTo(ChronoUnit.MICROS)) }

    fun notebook(): String {
        val all = sessions.all()
        return SessionLog.render(
            all,
            facts.findByMessages(all.flatMap { session -> session.messages.map { it.id } }),
            threads.all().associateBy { it.id },
        )
    }

    private fun open(command: SendMessagesCommand): SessionId {
        val openedAt = (command.messages.map { it.authoredAt } + Instant.now()).min()
        return sessions.open(Session(SessionId.mint(), openedAt, command.clientGroupRef, emptyList()))
    }
}
