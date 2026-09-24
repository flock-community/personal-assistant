package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.RelationId
import community.flock.personalassistant.domain.model.Subject
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import org.springframework.transaction.annotation.Transactional
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.sql.ResultSet
import java.time.Instant
import java.util.UUID

@Repository
class SqliteFactStore(private val jdbcClient: JdbcClient) : FactStore {

    @Transactional
    override fun save(fact: Fact) {
        jdbcClient.sql(
            """
            INSERT INTO facts (id, statement, subject_type, subject_id, provenance, valid_from, valid_to, embedding)
            VALUES (:id, :statement, :subjectType, :subjectId, :provenance, :validFrom, :validTo, :embedding)
            """.trimIndent(),
        )
            .param("id", fact.id.value.toString())
            .param("statement", fact.statement)
            .param("subjectType", subjectType(fact.subject))
            .param("subjectId", subjectId(fact.subject))
            .param("provenance", fact.provenance.name)
            .param("validFrom", encodeInstant(fact.validFrom))
            .param("validTo", fact.validTo?.let(::encodeInstant))
            .param("embedding", encodeEmbedding(fact.embedding))
            .update()

        jdbcClient.sql("INSERT INTO facts_fts (id, statement) VALUES (:id, :statement)")
            .param("id", fact.id.value.toString())
            .param("statement", fact.statement)
            .update()
    }

    override fun findById(id: FactId): Fact? =
        jdbcClient.sql("SELECT * FROM facts WHERE id = :id")
            .param("id", id.value.toString())
            .query { rs, _ -> rs.toFact() }
            .optional()
            .orElse(null)

    override fun searchByKeyword(query: String, limit: Int): List<Fact> {
        val matchQuery = toFtsMatchQuery(query) ?: return emptyList()
        return jdbcClient.sql(
            """
            SELECT facts.* FROM facts
            JOIN facts_fts ON facts.id = facts_fts.id
            WHERE facts_fts MATCH :query AND facts.valid_to IS NULL
            ORDER BY facts_fts.rank
            LIMIT :limit
            """.trimIndent(),
        )
            .param("query", matchQuery)
            .param("limit", limit)
            .query { rs, _ -> rs.toFact() }
            .list()
    }

    override fun searchByEmbedding(embedding: FloatArray, limit: Int): List<Fact> =
        jdbcClient.sql("SELECT * FROM facts ORDER BY vec_distance_cosine(embedding, :embedding) LIMIT :limit")
            .param("embedding", encodeEmbedding(embedding))
            .param("limit", limit)
            .query { rs, _ -> rs.toFact() }
            .list()

    @Transactional
    override fun erase(id: FactId) {
        jdbcClient.sql("DELETE FROM facts WHERE id = :id").param("id", id.value.toString()).update()
        jdbcClient.sql("DELETE FROM facts_fts WHERE id = :id").param("id", id.value.toString()).update()
    }

    private fun subjectType(subject: Subject): String = when (subject) {
        is Subject.User -> "USER"
        is Subject.Relation -> "RELATION"
    }

    private fun subjectId(subject: Subject): String? = when (subject) {
        is Subject.User -> null
        is Subject.Relation -> subject.id.value.toString()
    }

    private fun toSubject(type: String, id: String?): Subject = when (type) {
        "USER" -> Subject.User
        "RELATION" -> Subject.Relation(RelationId(UUID.fromString(id)))
        else -> error("Unknown subject type: $type")
    }

    // Each whitespace-separated token is quoted as an FTS5 string so punctuation and
    // reserved words (AND, NOT, column filters, unbalanced quotes) are matched literally.
    // The tokens are joined with OR: the query is the text of a user Message, and a Fact matches on any shared word.
    private fun toFtsMatchQuery(query: String): String? {
        val tokens = query.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (tokens.isEmpty()) return null
        return tokens.joinToString(" OR ") { "\"${it.replace("\"", "\"\"")}\"" }
    }

    private fun encodeInstant(instant: Instant): Long =
        instant.epochSecond * 1_000_000 + instant.nano / 1_000

    private fun decodeInstant(epochMicros: Long): Instant =
        Instant.ofEpochSecond(epochMicros / 1_000_000, (epochMicros % 1_000_000) * 1_000)

    private fun encodeEmbedding(embedding: FloatArray): ByteArray {
        val buffer = ByteBuffer.allocate(embedding.size * Float.SIZE_BYTES).order(ByteOrder.LITTLE_ENDIAN)
        embedding.forEach(buffer::putFloat)
        return buffer.array()
    }

    private fun decodeEmbedding(bytes: ByteArray): FloatArray {
        val buffer = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        return FloatArray(bytes.size / Float.SIZE_BYTES) { buffer.float }
    }

    private fun ResultSet.toFact(): Fact = Fact(
        id = FactId(UUID.fromString(getString("id"))),
        statement = getString("statement"),
        subject = toSubject(getString("subject_type"), getString("subject_id")),
        provenance = Provenance.valueOf(getString("provenance")),
        validFrom = decodeInstant(getLong("valid_from")),
        validTo = getObject("valid_to")?.let { decodeInstant(it as Long) },
        embedding = decodeEmbedding(getBytes("embedding")),
    )
}
