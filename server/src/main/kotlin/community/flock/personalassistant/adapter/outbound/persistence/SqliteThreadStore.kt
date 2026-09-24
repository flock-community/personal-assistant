package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import java.util.UUID

@Repository
class SqliteThreadStore(private val jdbcClient: JdbcClient) : ThreadStore {
    override fun all(): List<Thread> =
        jdbcClient.sql("SELECT id, name FROM threads ORDER BY name")
            .query { rs, _ -> Thread(ThreadId(UUID.fromString(rs.getString("id"))), rs.getString("name")) }
            .list()

    override fun save(thread: Thread) {
        jdbcClient.sql("INSERT INTO threads (id, name) VALUES (:id, :name)")
            .param("id", thread.id.value.toString())
            .param("name", thread.name)
            .update()
    }
}
