package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.Consolidation
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompts
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.ThreadSummary
import io.micrometer.observation.ObservationRegistry
import jakarta.annotation.PreDestroy
import org.slf4j.LoggerFactory
import org.springframework.boot.context.event.ApplicationReadyEvent
import org.springframework.context.event.EventListener
import org.springframework.stereotype.Service
import org.springframework.transaction.support.TransactionTemplate
import java.time.Duration
import java.time.Instant
import java.util.concurrent.Callable
import java.util.concurrent.Executors

@Service
class ConsolidationService(
    private val facts: FactStore,
    private val threads: ThreadStore,
    private val summaries: ThreadSummaryStore,
    private val model: ModelGateway,
    private val transactions: TransactionTemplate,
    private val observations: ObservationRegistry,
) : Consolidation {
    private val log = LoggerFactory.getLogger(javaClass)

    // Summaries are written one at a time, so a write that read the Facts earlier never saves over a newer one.
    private val writer = Executors.newSingleThreadExecutor(Thread.ofVirtual().name("thread-summaries").factory())

    /**
     * Records the Threads of the Session and of its Facts as pending before it returns, then writes their summaries
     * in the background. A summary the model does not write stays pending for the next start.
     */
    override fun consolidate(session: Session) {
        val threadIds = (facts.findByMessages(session.messages.map { it.id }).mapNotNull { it.threadId } + listOfNotNull(session.threadId)).distinct()
        summaries.markPending(threadIds)
        log.debug("consolidation pending session={} threads={}", session.id.value, threadIds.map { it.value })
        writePendingSummariesInBackground()
    }

    fun writePendingSummariesInBackground() {
        writer.execute(::writeAllPending)
    }

    /** Writes the pending summaries and returns when they are written. */
    @EventListener(ApplicationReadyEvent::class)
    fun writePendingSummaries() {
        writer.submit(Callable(::writeAllPending)).get()
    }

    @PreDestroy
    fun stop() {
        writer.shutdown()
    }

    private fun writeAllPending() {
        summaries.pending().forEach(::writeSummary)
    }

    /**
     * Writes the summary of the Thread from its current Facts, without its Terms: part 3 shows the Lexicon beside it.
     * A Thread with no such Facts has no summary.
     */
    private fun writeSummary(threadId: ThreadId) {
        val started = Instant.now()
        try {
            val current =
                observations.step("consolidation.read", "thread" to threadId.value) { step ->
                    facts.findCurrentByThread(threadId, FACTS_PER_SUMMARY).filter { it.part != ModelPart.TERM }.also { step.count("facts", it.size) }
                }
            if (current.isEmpty()) {
                observations.step("consolidation.save", "thread" to threadId.value) {
                    transactions.execute {
                        summaries.erase(threadId)
                        summaries.consolidated(threadId)
                    }
                }
                log.debug("thread summary erased thread={} facts=0", threadId.value)
                return
            }
            val thread = checkNotNull(threads.find(threadId)) { "no thread ${threadId.value} for a pending consolidation" }
            val text =
                observations.step("model.summarize", "thread" to threadId.value, "facts" to current.size) {
                    model.summarize(ThreadSummaryPrompts.build(thread, current)).trim()
                }
            observations.step("consolidation.save", "thread" to threadId.value) {
                transactions.execute {
                    summaries.save(ThreadSummary(threadId, text, current.map { it.id }))
                    summaries.consolidated(threadId)
                }
            }
            log.debug("thread summary written thread={} facts={} tookMs={}", threadId.value, current.size, Duration.between(started, Instant.now()).toMillis())
        } catch (e: RuntimeException) {
            // Only the type: the message can carry model output, and logs hold no Personal Data.
            log.warn("Thread summary failed for thread {} after {} ms: {}; it is written again at the next start", threadId.value, Duration.between(started, Instant.now()).toMillis(), e.javaClass.name)
        }
    }

    companion object {
        /** The newest current Facts of a Thread that one summary is written from, so the prompt fits the window. */
        private const val FACTS_PER_SUMMARY = 100
    }
}
