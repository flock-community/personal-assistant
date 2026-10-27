package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.PageSources
import community.flock.personalassistant.application.port.outbound.PendingEdit
import community.flock.personalassistant.application.port.outbound.WrittenPage
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import org.springframework.transaction.annotation.Transactional
import java.util.UUID

@Repository
class SqlitePageSources(private val jdbcClient: JdbcClient) : PageSources {

    override fun all(): List<WrittenPage> {
        val sources =
            jdbcClient.sql("SELECT path, fact_id FROM notebook_page_sources ORDER BY fact_id")
                .query { rs, _ -> rs.getString("path") to FactId(UUID.fromString(rs.getString("fact_id"))) }
                .list()
                .groupBy({ it.first }, { it.second })
        return jdbcClient.sql("SELECT * FROM notebook_pages ORDER BY path")
            .query { rs, _ ->
                val path = rs.getString("path")
                WrittenPage(
                    path = path,
                    title = rs.getString("title"),
                    content = rs.getString("content"),
                    sourceHash = rs.getString("source_hash"),
                    sources = sources[path].orEmpty(),
                    fromSourcesOnly = rs.getInt("from_sources_only") == 1,
                    pendingEdit =
                        rs.getString("pending_message_id")?.let { PendingEdit(SessionId(rs.getString("pending_session_id")), MessageId(UUID.fromString(it))) },
                )
            }.list()
    }

    @Transactional
    override fun save(page: WrittenPage) {
        delete(page.path)
        jdbcClient.sql(
            """
            INSERT INTO notebook_pages (path, title, content, source_hash, from_sources_only, pending_session_id, pending_message_id)
            VALUES (:path, :title, :content, :sourceHash, :fromSourcesOnly, :pendingSession, :pendingMessage)
            """.trimIndent(),
        )
            .param("path", page.path)
            .param("title", page.title)
            .param("content", page.content)
            .param("sourceHash", page.sourceHash)
            .param("fromSourcesOnly", if (page.fromSourcesOnly) 1 else 0)
            .param("pendingSession", page.pendingEdit?.sessionId?.value)
            .param("pendingMessage", page.pendingEdit?.messageId?.value?.toString())
            .update()
        page.sources.distinct().forEach { factId ->
            jdbcClient.sql("INSERT INTO notebook_page_sources (path, fact_id) VALUES (:path, :factId)")
                .param("path", page.path)
                .param("factId", factId.value.toString())
                .update()
        }
    }

    // The rows in notebook_page_sources go with it (ON DELETE CASCADE).
    override fun delete(path: String) {
        jdbcClient.sql("DELETE FROM notebook_pages WHERE path = :path").param("path", path).update()
    }

    override fun citing(factId: FactId): List<String> =
        jdbcClient.sql("SELECT path FROM notebook_page_sources WHERE fact_id = :factId ORDER BY path")
            .param("factId", factId.value.toString())
            .query { rs, _ -> rs.getString("path") }
            .list()

    @Transactional
    override fun release(factIds: Collection<FactId>): List<String> {
        val paths = factIds.flatMap(::citing).distinct()
        factIds.forEach { factId ->
            jdbcClient.sql("DELETE FROM notebook_page_sources WHERE fact_id = :factId").param("factId", factId.value.toString()).update()
        }
        paths.forEach { path ->
            jdbcClient.sql("UPDATE notebook_pages SET source_hash = NULL, from_sources_only = 1 WHERE path = :path").param("path", path).update()
        }
        return paths
    }
}
