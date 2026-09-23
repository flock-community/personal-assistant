package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.sql.Connection
import java.sql.DriverManager
import java.sql.ResultSet
import java.time.Instant
import java.util.UUID
import org.sqlite.SQLiteConfig

class SqliteFactStore(path: String, vecExtensionPath: String) : FactStore, AutoCloseable {

    private val connection: Connection = DriverManager.getConnection(
        "jdbc:sqlite:$path",
        SQLiteConfig().apply { enableLoadExtension(true) }.toProperties(),
    ).apply {
        prepareStatement("SELECT load_extension(?)").use { statement ->
            statement.setString(1, vecExtensionPath)
            statement.execute()
        }
        createStatement().use { statement ->
            statement.execute(
                """
                CREATE TABLE IF NOT EXISTS facts (
                    id TEXT PRIMARY KEY,
                    statement TEXT NOT NULL,
                    subject_type TEXT NOT NULL,
                    subject_id TEXT,
                    provenance TEXT NOT NULL,
                    valid_from INTEGER NOT NULL,
                    valid_to INTEGER,
                    embedding BLOB NOT NULL,
                    CHECK ((subject_type = 'USER') = (subject_id IS NULL))
                )
                """.trimIndent(),
            )
            statement.execute(
                "CREATE VIRTUAL TABLE IF NOT EXISTS facts_fts USING fts5(id UNINDEXED, statement)",
            )
            statement.execute("INSERT INTO facts_fts(facts_fts, rank) VALUES('secure-delete', 1)")
        }
    }

    @Synchronized
    override fun save(fact: Fact) {
        connection.autoCommit = false
        try {
            connection.prepareStatement(
                """
                INSERT INTO facts (id, statement, subject_type, subject_id, provenance, valid_from, valid_to, embedding)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                """.trimIndent(),
            ).use { statement ->
                statement.setString(1, fact.id.toString())
                statement.setString(2, fact.statement)
                statement.setString(3, subjectType(fact.subject))
                statement.setString(4, subjectId(fact.subject))
                statement.setString(5, fact.provenance.name)
                statement.setLong(6, encodeInstant(fact.validFrom))
                statement.setObject(7, fact.validTo?.let(::encodeInstant))
                statement.setBytes(8, encodeEmbedding(fact.embedding))
                statement.executeUpdate()
            }
            connection.prepareStatement("INSERT INTO facts_fts (id, statement) VALUES (?, ?)").use { statement ->
                statement.setString(1, fact.id.toString())
                statement.setString(2, fact.statement)
                statement.executeUpdate()
            }
            connection.commit()
        } catch (e: Exception) {
            connection.rollback()
            throw e
        } finally {
            connection.autoCommit = true
        }
    }

    @Synchronized
    override fun findById(id: UUID): Fact? =
        connection.prepareStatement("SELECT * FROM facts WHERE id = ?").use { statement ->
            statement.setString(1, id.toString())
            statement.executeQuery().use { rows -> if (rows.next()) rows.toFact() else null }
        }

    @Synchronized
    override fun searchByKeyword(query: String): List<Fact> {
        val matchQuery = toFtsMatchQuery(query) ?: return emptyList()
        return connection.prepareStatement(
            """
            SELECT facts.* FROM facts
            JOIN facts_fts ON facts.id = facts_fts.id
            WHERE facts_fts MATCH ?
            """.trimIndent(),
        ).use { statement ->
            statement.setString(1, matchQuery)
            statement.executeQuery().use { rows ->
                val results = mutableListOf<Fact>()
                while (rows.next()) results += rows.toFact()
                results
            }
        }
    }

    @Synchronized
    override fun nearest(embedding: FloatArray, limit: Int): List<Fact> =
        connection.prepareStatement(
            "SELECT * FROM facts ORDER BY vec_distance_cosine(embedding, ?) LIMIT ?",
        ).use { statement ->
            statement.setBytes(1, encodeEmbedding(embedding))
            statement.setInt(2, limit)
            statement.executeQuery().use { rows ->
                val results = mutableListOf<Fact>()
                while (rows.next()) results += rows.toFact()
                results
            }
        }

    @Synchronized
    override fun erase(id: UUID) {
        connection.autoCommit = false
        try {
            connection.prepareStatement("DELETE FROM facts WHERE id = ?").use { statement ->
                statement.setString(1, id.toString())
                statement.executeUpdate()
            }
            connection.prepareStatement("DELETE FROM facts_fts WHERE id = ?").use { statement ->
                statement.setString(1, id.toString())
                statement.executeUpdate()
            }
            connection.commit()
        } catch (e: Exception) {
            connection.rollback()
            throw e
        } finally {
            connection.autoCommit = true
        }
    }

    override fun close() {
        connection.close()
    }

    private fun subjectType(subject: Subject): String = when (subject) {
        is Subject.User -> "USER"
        is Subject.Relation -> "RELATION"
    }

    private fun subjectId(subject: Subject): String? = when (subject) {
        is Subject.User -> null
        is Subject.Relation -> subject.id.toString()
    }

    private fun toSubject(type: String, id: String?): Subject = when (type) {
        "USER" -> Subject.User
        "RELATION" -> Subject.Relation(UUID.fromString(id))
        else -> error("Unknown subject type: $type")
    }

    // Each whitespace-separated token is quoted as an FTS5 string so punctuation and
    // reserved words (AND, NOT, column filters, unbalanced quotes) are matched literally.
    private fun toFtsMatchQuery(query: String): String? {
        val tokens = query.trim().split(Regex("\\s+")).filter { it.isNotEmpty() }
        if (tokens.isEmpty()) return null
        return tokens.joinToString(" ") { "\"${it.replace("\"", "\"\"")}\"" }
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
        id = UUID.fromString(getString("id")),
        statement = getString("statement"),
        subject = toSubject(getString("subject_type"), getString("subject_id")),
        provenance = Provenance.valueOf(getString("provenance")),
        validFrom = decodeInstant(getLong("valid_from")),
        validTo = getObject("valid_to")?.let { decodeInstant(it as Long) },
        embedding = decodeEmbedding(getBytes("embedding")),
    )
}
