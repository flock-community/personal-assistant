package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.ThreadSummaryStore
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.ThreadSummary
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import org.springframework.transaction.annotation.Transactional
import java.util.UUID

@Repository
class SqliteThreadSummaryStore(private val jdbcClient: JdbcClient) : ThreadSummaryStore {

    override fun find(threadId: ThreadId): ThreadSummary? {
        val text =
            jdbcClient.sql("SELECT text FROM thread_summaries WHERE thread_id = :threadId")
                .param("threadId", threadId.value.toString())
                .query(String::class.java)
                .optional()
                .orElse(null) ?: return null
        val madeFrom =
            jdbcClient.sql("SELECT fact_id FROM thread_summary_facts WHERE thread_id = :threadId ORDER BY fact_id")
                .param("threadId", threadId.value.toString())
                .query { rs, _ -> FactId(UUID.fromString(rs.getString("fact_id"))) }
                .list()
        return ThreadSummary(threadId, text, madeFrom)
    }

    @Transactional
    override fun save(summary: ThreadSummary) {
        erase(summary.threadId)
        jdbcClient.sql("INSERT INTO thread_summaries (thread_id, text) VALUES (:threadId, :text)")
            .param("threadId", summary.threadId.value.toString())
            .param("text", summary.text)
            .update()
        summary.madeFrom.distinct().forEach { factId ->
            jdbcClient.sql("INSERT INTO thread_summary_facts (thread_id, fact_id) VALUES (:threadId, :factId)")
                .param("threadId", summary.threadId.value.toString())
                .param("factId", factId.value.toString())
                .update()
        }
    }

    // The rows in thread_summary_facts go with it (ON DELETE CASCADE).
    override fun erase(threadId: ThreadId) {
        jdbcClient.sql("DELETE FROM thread_summaries WHERE thread_id = :threadId").param("threadId", threadId.value.toString()).update()
    }

    override fun threadsMadeFrom(factId: FactId): List<ThreadId> =
        jdbcClient.sql("SELECT thread_id FROM thread_summary_facts WHERE fact_id = :factId")
            .param("factId", factId.value.toString())
            .query { rs, _ -> ThreadId(UUID.fromString(rs.getString("thread_id"))) }
            .list()

    @Transactional
    override fun eraseMadeFrom(factId: FactId): List<ThreadId> = threadsMadeFrom(factId).onEach(::erase)

    override fun markPending(threadIds: Collection<ThreadId>) {
        threadIds.forEach { threadId ->
            jdbcClient.sql("INSERT OR IGNORE INTO pending_consolidations (thread_id) VALUES (:threadId)")
                .param("threadId", threadId.value.toString())
                .update()
        }
    }

    override fun pending(): List<ThreadId> =
        jdbcClient.sql("SELECT thread_id FROM pending_consolidations")
            .query { rs, _ -> ThreadId(UUID.fromString(rs.getString("thread_id"))) }
            .list()

    override fun consolidated(threadId: ThreadId) {
        jdbcClient.sql("DELETE FROM pending_consolidations WHERE thread_id = :threadId").param("threadId", threadId.value.toString()).update()
    }
}
