package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.domain.context.ActiveThread
import community.flock.personalassistant.domain.context.Budget
import community.flock.personalassistant.domain.context.ContextAssembler
import community.flock.personalassistant.domain.context.OnboardingLength
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.context.SystemFraming
import community.flock.personalassistant.domain.context.TokenCounter
import community.flock.personalassistant.domain.extraction.ExtractionPrompts
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import org.slf4j.LoggerFactory
import org.springframework.boot.context.properties.bind.Binder
import org.springframework.core.env.Environment
import org.springframework.scheduling.annotation.Async
import org.springframework.stereotype.Service
import java.time.Clock
import java.time.Duration
import java.time.Instant

/** How many Facts Recall hands to Context Assembly, and the full-text score a Fact needs to be one of them (ADR 0015). */
data class RecallSettings(val limit: Int, val minScore: Double)

@Service
class ReplyService(
    private val sessions: SessionRepository,
    private val model: ModelGateway,
    private val facts: FactStore,
    private val threads: ThreadStore,
    private val tokens: TokenCounter,
    private val clock: Clock,
    environment: Environment,
) {
    private val log = LoggerFactory.getLogger(javaClass)
    private val budget = Binder.get(environment).bind("context", Budget::class.java).get()
    private val onboardingLength = Binder.get(environment).bind("onboarding", OnboardingLength::class.java).get()
    private val recallSettings = Binder.get(environment).bind("context.recall", RecallSettings::class.java).get()

    @Async
    fun replyTo(sessionId: SessionId, batch: List<UserMessage>) {
        val session = extract(sessions.find(sessionId) ?: return, batch)
        val thread = session.threadId?.let(threads::find)
        val history = session.messages.filter { message -> batch.none { it.id == message.id } }
        val recalled = recall(ContextAssembler.deriveVerbatimTurns(history, batch, budget, tokens), batch)

        // Parts 2 and 3's Lexicon arrive with PER-47 and PER-48; session state beyond the intent with PER-50.
        val context =
            ContextAssembler.assemble(
                framing = SystemFraming.forSession(session, clock.instant(), onboardingLength),
                preferences = emptyList(),
                thread = thread?.let { ActiveThread(it.name, emptyList()) },
                recalled = recalled,
                history = history,
                sessionState = session.intent?.let { SessionState(intent = it, language = null, constraints = emptyList(), decisions = emptyList(), openQuestions = emptyList()) },
                current = batch,
                budget = budget,
                tokens = tokens,
            )
        // Threat model, logging requirement 1: identifiers, counts and timings only. Never text.
        log.debug(
            "contacting model session={} answers={} turns={} recalled={} systemTokens={}",
            sessionId.value,
            batch.map { it.id.value },
            context.messages.size,
            recalled.size,
            tokens.count(context.system),
        )
        val started = Instant.now()
        val text = model.reply(context)
        val reply =
            AssistantMessage(
                MessageId.mint(),
                Instant.now(),
                text,
                batch.map { it.id },
                recalled.map { it.id },
            )
        log.debug(
            "model replied session={} replyId={} replyTokens={} tookMs={}",
            sessionId.value,
            reply.id.value,
            tokens.count(text),
            Duration.between(started, reply.authoredAt).toMillis(),
        )
        sessions.append(sessionId, listOf(reply))
    }

    /** Writes Facts from each Message, supersedes the Facts they contradict, and updates the Thread and intent. */
    private fun extract(session: Session, batch: List<UserMessage>): Session {
        var threadId = session.threadId
        var intent = session.intent
        for (message in batch) {
            val known = threads.all()
            val active = known.find { it.id == threadId }
            val current = active?.let { facts.findCurrentByThread(it.id, THREAD_FACT_LIMIT) }.orEmpty()
            val reply =
                try {
                    model.extract(ExtractionPrompts.build(message, known, active, current))
                } catch (e: RuntimeException) {
                    // Only the type: the message can carry model output, and logs hold no Personal Data.
                    log.warn("Extraction failed for message {}: {}", message.id.value, e.javaClass.name)
                    continue
                }

            val thread = threadNamed(reply.thread, known) ?: active
            threadId = thread?.id
            intent = reply.intent.ifBlank { intent }
            reply.supersedes.mapNotNull(current::getOrNull).forEach { facts.supersede(it.id, message.authoredAt) }
            reply.statements.filter { it.isNotBlank() }.forEach { statement ->
                facts.save(
                    Fact(
                        id = FactId.mint(),
                        statement = statement.trim(),
                        subject = Subject.User,
                        provenance = Provenance.ASSERTED,
                        validFrom = message.authoredAt,
                        validTo = null,
                        threadId = threadId,
                        messageId = message.id,
                        embedding = null,
                    ),
                )
            }
        }
        return sessions.update(session.id) { it.copy(threadId = threadId, intent = intent) } ?: session
    }

    private fun threadNamed(name: String, known: List<Thread>): Thread? {
        val trimmed = name.trim().ifEmpty { return null }
        return known.find { it.name.equals(trimmed, ignoreCase = true) }
            ?: Thread(ThreadId.mint(), trimmed).let { new ->
                threads.save(new)
                threads.all().first { it.name.equals(trimmed, ignoreCase = true) }
            }
    }

    /**
     * Current Facts of any Thread that match the user's words in the batch and in part 5, best match first.
     * The assistant's replies are not searched. Facts from the batch itself are not earlier Facts.
     */
    private fun recall(verbatimTurns: List<Message>, batch: List<UserMessage>): List<Fact> {
        val batchIds = batch.map { it.id }.toSet()
        val earlierUserTurns = verbatimTurns.filterIsInstance<UserMessage>().filter { it.id !in batchIds }
        val query = (earlierUserTurns + batch).joinToString("\n") { it.text }
        return facts.searchByKeyword(query, recallSettings.limit, recallSettings.minScore)
            .filter { it.messageId !in batchIds }
    }

    companion object {
        const val THREAD_FACT_LIMIT = 100
    }
}
