package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.ThreadId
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
            INSERT INTO facts (id, statement, subject_type, subject_id, provenance, valid_from, valid_to, thread_id, message_id, embedding, part, linked_to)
            VALUES (:id, :statement, :subjectType, :subjectId, :provenance, :validFrom, :validTo, :threadId, :messageId, :embedding, :part, :linkedTo)
            """.trimIndent(),
        )
            .param("id", fact.id.value.toString())
            .param("statement", fact.statement)
            .param("subjectType", subjectType(fact.subject))
            .param("subjectId", subjectId(fact.subject))
            .param("provenance", fact.provenance.name)
            .param("validFrom", encodeInstant(fact.validFrom))
            .param("validTo", fact.validTo?.let(::encodeInstant))
            .param("threadId", fact.threadId?.value?.toString())
            .param("messageId", fact.messageId.value.toString())
            .param("embedding", fact.embedding?.let(::encodeEmbedding))
            .param("part", fact.part?.name)
            .param("linkedTo", fact.linkedTo?.value?.toString())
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

    // FTS5's rank is the bm25 score negated: lower is a better match.
    override fun searchByKeyword(query: String, limit: Int, minScore: Double): List<Fact> {
        val matchQuery = toFtsMatchQuery(query) ?: return emptyList()
        return jdbcClient.sql(
            """
            SELECT facts.* FROM facts
            JOIN facts_fts ON facts.id = facts_fts.id
            WHERE facts_fts MATCH :query AND facts.valid_to IS NULL AND -facts_fts.rank >= :minScore
            ORDER BY facts_fts.rank
            LIMIT :limit
            """.trimIndent(),
        )
            .param("query", matchQuery)
            .param("minScore", minScore)
            .param("limit", limit)
            .query { rs, _ -> rs.toFact() }
            .list()
    }

    // The query compares with every current embedding; there is no index (ADR 0017).
    override fun searchByEmbedding(embedding: FloatArray, limit: Int, maxDistance: Double): List<Fact> =
        jdbcClient.sql(
            """
            SELECT * FROM (SELECT *, vec_distance_cosine(embedding, :embedding) AS distance FROM facts WHERE embedding IS NOT NULL AND valid_to IS NULL)
            WHERE distance <= :maxDistance
            ORDER BY distance
            LIMIT :limit
            """.trimIndent(),
        )
            .param("embedding", encodeEmbedding(embedding))
            .param("maxDistance", maxDistance)
            .param("limit", limit)
            .query { rs, _ -> rs.toFact() }
            .list()

    override fun findCurrentWithoutEmbedding(limit: Int): List<Fact> =
        jdbcClient.sql("SELECT * FROM facts WHERE embedding IS NULL AND valid_to IS NULL ORDER BY valid_from LIMIT :limit")
            .param("limit", limit)
            .query { rs, _ -> rs.toFact() }
            .list()

    override fun setEmbedding(id: FactId, embedding: FloatArray) {
        jdbcClient.sql("UPDATE facts SET embedding = :embedding WHERE id = :id")
            .param("id", id.value.toString())
            .param("embedding", encodeEmbedding(embedding))
            .update()
    }

    override fun findCurrentByThread(threadId: ThreadId, limit: Int): List<Fact> =
        jdbcClient.sql("SELECT * FROM facts WHERE thread_id = :threadId AND valid_to IS NULL ORDER BY valid_from DESC LIMIT :limit")
            .param("threadId", threadId.value.toString())
            .param("limit", limit)
            .query { rs, _ -> rs.toFact() }
            .list()

    override fun findCurrentPreferences(): List<Fact> =
        jdbcClient.sql("SELECT * FROM facts WHERE part = 'PREFERENCE' AND valid_to IS NULL ORDER BY valid_from DESC")
            .query { rs, _ -> rs.toFact() }
            .list()

    override fun findCurrentTerms(threadId: ThreadId): List<Fact> =
        jdbcClient.sql("SELECT * FROM facts WHERE part = 'TERM' AND thread_id = :threadId AND valid_to IS NULL ORDER BY valid_from DESC")
            .param("threadId", threadId.value.toString())
            .query { rs, _ -> rs.toFact() }
            .list()

    override fun findByMessages(messageIds: Collection<MessageId>): List<Fact> {
        if (messageIds.isEmpty()) return emptyList()
        return jdbcClient.sql("SELECT * FROM facts WHERE message_id IN (:messageIds) ORDER BY valid_from")
            .param("messageIds", messageIds.map { it.value.toString() })
            .query { rs, _ -> rs.toFact() }
            .list()
    }

    override fun findByRelations(ids: Collection<RelationId>): List<Fact> {
        if (ids.isEmpty()) return emptyList()
        return jdbcClient.sql("SELECT * FROM facts WHERE (subject_type = 'RELATION' AND subject_id IN (:ids)) OR linked_to IN (:ids) ORDER BY valid_from")
            .param("ids", ids.map { it.value.toString() })
            .query { rs, _ -> rs.toFact() }
            .list()
    }

    override fun findCurrentLinks(): List<Fact> =
        jdbcClient.sql("SELECT * FROM facts WHERE linked_to IS NOT NULL AND valid_to IS NULL")
            .query { rs, _ -> rs.toFact() }
            .list()

    override fun supersede(id: FactId, at: Instant) {
        jdbcClient.sql("UPDATE facts SET valid_to = :at WHERE id = :id AND valid_to IS NULL")
            .param("id", id.value.toString())
            .param("at", encodeInstant(at))
            .update()
    }

    @Transactional
    override fun correct(id: FactId, statement: String, embedding: FloatArray?) {
        val updated =
            jdbcClient.sql("UPDATE facts SET statement = :statement, embedding = :embedding WHERE id = :id")
                .param("id", id.value.toString())
                .param("statement", statement)
                .param("embedding", embedding?.let(::encodeEmbedding))
                .update()
        if (updated == 0) return
        jdbcClient.sql("UPDATE facts_fts SET statement = :statement WHERE id = :id")
            .param("id", id.value.toString())
            .param("statement", statement)
            .update()
    }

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
        threadId = getString("thread_id")?.let { ThreadId(UUID.fromString(it)) },
        messageId = MessageId(UUID.fromString(getString("message_id"))),
        embedding = getBytes("embedding")?.let(::decodeEmbedding),
        part = getString("part")?.let(ModelPart::valueOf),
        linkedTo = getString("linked_to")?.let { RelationId(UUID.fromString(it)) },
    )
}
