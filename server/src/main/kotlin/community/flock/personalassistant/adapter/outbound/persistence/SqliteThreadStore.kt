package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import java.sql.ResultSet
import java.util.UUID

@Repository
class SqliteThreadStore(private val jdbcClient: JdbcClient) : ThreadStore {
    override fun all(): List<Thread> = jdbcClient.sql("SELECT id, name FROM threads ORDER BY name").query(::toThread).list()

    override fun find(id: ThreadId): Thread? =
        jdbcClient.sql("SELECT id, name FROM threads WHERE id = :id").param("id", id.value.toString()).query(::toThread).optional().orElse(null)

    private fun toThread(rs: ResultSet, row: Int) = Thread(ThreadId(UUID.fromString(rs.getString("id"))), rs.getString("name"))

    override fun save(thread: Thread) {
        jdbcClient.sql("INSERT OR IGNORE INTO threads (id, name) VALUES (:id, :name)")
            .param("id", thread.id.value.toString())
            .param("name", thread.name)
            .update()
    }
}
