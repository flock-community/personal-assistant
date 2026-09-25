package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.RelationStore
import community.flock.personalassistant.domain.model.Relation
import community.flock.personalassistant.domain.model.RelationId
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import java.sql.ResultSet
import java.util.UUID

@Repository
class SqliteRelationStore(private val jdbcClient: JdbcClient) : RelationStore {
    override fun all(): List<Relation> = jdbcClient.sql("SELECT id, name FROM relations ORDER BY name").query(::toRelation).list()

    override fun find(id: RelationId): Relation? =
        jdbcClient.sql("SELECT id, name FROM relations WHERE id = :id").param("id", id.value.toString()).query(::toRelation).optional().orElse(null)

    override fun named(name: String): Relation {
        jdbcClient.sql("INSERT OR IGNORE INTO relations (id, name) VALUES (:id, :name)")
            .param("id", RelationId.mint().value.toString())
            .param("name", name)
            .update()
        return jdbcClient.sql("SELECT id, name FROM relations WHERE name = :name").param("name", name).query(::toRelation).single()
    }

    override fun erase(id: RelationId) {
        jdbcClient.sql("DELETE FROM relations WHERE id = :id").param("id", id.value.toString()).update()
    }

    private fun toRelation(rs: ResultSet, row: Int) = Relation(RelationId(UUID.fromString(rs.getString("id"))), rs.getString("name"))
}
