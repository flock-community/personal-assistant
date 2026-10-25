package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.domain.model.FactId
import org.slf4j.LoggerFactory
import org.springframework.stereotype.Service
import org.springframework.transaction.support.TransactionTemplate

@Service
class EraseService(
    private val facts: FactStore,
    private val summaries: ThreadSummaryStore,
    private val consolidation: ConsolidationService,
    private val notebook: NotebookService,
    private val transactions: TransactionTemplate,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    /**
     * ADR 0001: destroys the Fact and every Thread summary made from it in one transaction, then writes those
     * summaries again from the Facts that remain. A summary is never edited to take one Fact out. The Notebook export
     * is written again before it returns, so the erased Fact is gone from the folder too (ADR 0023).
     */
    fun erase(id: FactId) {
        val threadIds =
            checkNotNull(
                transactions.execute {
                    summaries.eraseMadeFrom(id).also { threadIds ->
                        summaries.markPending(threadIds)
                        facts.erase(id)
                    }
                },
            )
        log.debug("erased fact={} summaries={}", id.value, threadIds.map { it.value })
        consolidation.writePendingSummaries()
        notebook.export()
    }
}
