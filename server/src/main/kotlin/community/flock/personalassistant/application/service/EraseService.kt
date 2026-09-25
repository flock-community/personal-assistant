package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.RelationStore
import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.RelationId
import org.slf4j.LoggerFactory
import org.springframework.stereotype.Service
import org.springframework.transaction.support.TransactionTemplate

@Service
class EraseService(
    private val facts: FactStore,
    private val summaries: ThreadSummaryStore,
    private val relations: RelationStore,
    private val consolidation: ConsolidationService,
    private val transactions: TransactionTemplate,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    /**
     * ADR 0001: destroys the Fact and every Thread summary made from it in one transaction, then writes those
     * summaries again from the Facts that remain. A summary is never edited to take one Fact out.
     */
    fun erase(id: FactId) {
        eraseFacts({ listOf(id) }) {}
    }

    /**
     * Erase Subject (ADR 0007, threat model requirement 11): destroys every Fact about the Relation, every link Fact
     * that names it, and the Relation, as [erase] does for one Fact. No reference to the Relation remains.
     * Facts about the user that mention the person stay.
     */
    fun eraseSubject(id: RelationId) {
        eraseFacts({ facts.findByRelations(listOf(id)).map { it.id } }) { relations.erase(id) }
    }

    /** Erases the Facts [select] returns and runs [andThen], in one transaction, then writes the summaries made from them again. */
    private fun eraseFacts(select: () -> List<FactId>, andThen: () -> Unit) {
        val (ids, threadIds) =
            checkNotNull(
                transactions.execute {
                    val ids = select()
                    ids to ids.flatMap(summaries::eraseMadeFrom).distinct().also { threadIds ->
                        summaries.markPending(threadIds)
                        ids.forEach(facts::erase)
                        andThen()
                    }
                },
            )
        log.debug("erased facts={} summaries={}", ids.map { it.value }, threadIds.map { it.value })
        consolidation.writePendingSummaries()
    }
}
