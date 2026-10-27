package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.inbound.SendMessagesCommand
import community.flock.personalassistant.application.port.inbound.SendMessagesResult
import community.flock.personalassistant.application.port.outbound.ApprovalStore
import community.flock.personalassistant.application.port.outbound.Consolidation
import community.flock.personalassistant.application.port.outbound.DisclosureStore
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ListedSession
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.SessionStateStore
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.audit.AuditExport
import community.flock.personalassistant.domain.audit.AuditPage
import io.micrometer.observation.ObservationRegistry
import org.slf4j.LoggerFactory
import org.springframework.stereotype.Service
import java.time.Instant
import java.time.temporal.ChronoUnit

@Service
class SessionService(
    private val sessions: SessionRepository,
    private val sessionStates: SessionStateStore,
    private val replyService: ReplyService,
    private val facts: FactStore,
    private val threads: ThreadStore,
    private val consolidation: Consolidation,
    private val summaries: ThreadSummaryStore,
    private val notebook: NotebookService,
    private val approvals: ApprovalStore,
    private val disclosures: DisclosureStore,
    private val observations: ObservationRegistry,
) {
    fun get(id: SessionId): Session? = sessions.find(id)

    /** Every Session with a Message from the user, newest first. One the user has said nothing in is not listed. */
    fun list(): List<ListedSession> = sessions.listed()

    /** The user opens a Session. An Onboarding Session starts with the opening Message. */
    fun open(onboarding: Boolean): Session {
        val id = sessions.open(Session(SessionId.mint(), Instant.now(), null, emptyList()))
        if (onboarding) sessions.append(id, listOf(AssistantMessage(MessageId.mint(), Instant.now(), OPENING_MESSAGE, emptyList())))
        log.debug("opened session={} onboarding={}", id.value, onboarding)
        return checkNotNull(sessions.find(id))
    }

    /** The Facts that the replies of the session were given. An erased Fact is absent. */
    fun recalledFacts(session: Session): Map<FactId, Fact> =
        session.messages.filterIsInstance<AssistantMessage>().flatMap { it.recalled }.distinct()
            .mapNotNull(facts::findById).associateBy { it.id }

    fun send(command: SendMessagesCommand): SendMessagesResult =
        observations.step("batch.receive", "session" to command.sessionId?.value, "messages" to command.messages.size) { sendInStep(command) }

    private fun sendInStep(command: SendMessagesCommand): SendMessagesResult {
        val sessionId =
            command.sessionId?.also { if (sessions.find(it) == null) return SendMessagesResult.UnknownSession(it) }
                ?: open(command)
        if (sessions.find(sessionId)?.isClosed == true) return SendMessagesResult.ClosedSession(sessionId)

        val new = sessions.append(sessionId, command.messages)
        log.debug(
            "received batch session={} messageIds={} new={}",
            sessionId.value,
            command.messages.map { it.id.value },
            new.size,
        )
        if (new.isNotEmpty()) {
            replyService.replyTo(sessionId, new)
        }

        return SendMessagesResult.Accepted(sessionId, command.messages.map { it.id })
    }

    /** ADR 0011: only the user closes a Session. Closing twice keeps the first close time and consolidates once. */
    fun close(id: SessionId): Session? = observations.step("session.close", "session" to id.value) { closeInStep(id) }

    private fun closeInStep(id: SessionId): Session? {
        val wasOpen = sessions.find(id)?.isClosed == false
        val closed = sessions.update(id) { it.copy(closedAt = it.closedAt ?: Instant.now().truncatedTo(ChronoUnit.MICROS)) } ?: return null
        approvals.endSessionApprovals(id)
        if (wasOpen) {
            consolidation.consolidate(closed)
            notebook.updateInBackground()
        }
        return closed
    }

    /** The Audit Export: every Session, Thread and Subject as linked pages, inferred and superseded Facts and Thread summaries included. */
    fun audit(): List<AuditPage> {
        val all = sessions.all()
        val stored = facts.findByMessages(all.flatMap { session -> session.messages.map { it.id } })
        val allThreads = threads.all()
        val states = all.mapNotNull { session -> sessionStates.find(session.id)?.let { session.id to it } }.toMap()
        return AuditExport.render(all, stored, allThreads.associateBy { it.id }, allThreads.mapNotNull { summaries.find(it.id) }.associateBy { it.threadId }, states, disclosures.all(), all.map { sessions.exchanges(it.id) }.fold(emptyMap()) { merged, byReply -> merged + byReply })
            .also { log.debug("rendered audit export pages={} sessions={} facts={}", it.size, all.size, stored.size) }
    }

    private fun open(command: SendMessagesCommand): SessionId {
        val openedAt = (command.messages.map { it.authoredAt } + Instant.now()).min()
        return sessions.open(Session(SessionId.mint(), openedAt, command.clientGroupRef, emptyList()))
    }

    companion object {
        // Threat model, logging requirement 1: identifiers, counts and timings only. Never text.
        private val log = LoggerFactory.getLogger(SessionService::class.java)

        /** Fixed text, no model writes it (docs/spec/onboarding.md). */
        val OPENING_MESSAGE: String =
            checkNotNull(SessionService::class.java.classLoader.getResourceAsStream("framing/opening-message.md")) {
                "missing resource framing/opening-message.md"
            }.bufferedReader().use { it.readText() }.trimEnd()
    }
}
