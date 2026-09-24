package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import org.springframework.transaction.annotation.Transactional
import java.sql.ResultSet
import java.time.Instant
import java.util.UUID

@Repository
class SqliteSessionRepository(private val jdbcClient: JdbcClient) : SessionRepository {

    @Transactional(readOnly = true)
    override fun find(id: SessionId): Session? {
        val session = jdbcClient.sql("SELECT * FROM sessions WHERE id = :id")
            .param("id", id.value)
            .query { rs, _ ->
                Session(
                    id = SessionId(rs.getString("id")),
                    openedAt = decodeInstant(rs.getLong("opened_at")),
                    clientGroupRef = rs.getString("client_group_ref")?.let(::ClientGroupRef),
                    messages = emptyList(),
                )
            }
            .optional()
            .orElse(null) ?: return null

        val messages = jdbcClient.sql("SELECT * FROM messages WHERE session_id = :sessionId ORDER BY rowid")
            .param("sessionId", id.value)
            .query { rs, _ -> rs.toMessage() }
            .list()
        return session.copy(messages = messages)
    }

    @Transactional
    override fun open(session: Session): SessionId {
        jdbcClient.sql(
            """
            INSERT INTO sessions (id, opened_at, client_group_ref) VALUES (:id, :openedAt, :clientGroupRef)
            ON CONFLICT (client_group_ref) DO NOTHING
            """.trimIndent(),
        )
            .param("id", session.id.value)
            .param("openedAt", encodeInstant(session.openedAt))
            .param("clientGroupRef", session.clientGroupRef?.value)
            .update()

        val ref = session.clientGroupRef ?: return session.id
        return jdbcClient.sql("SELECT id FROM sessions WHERE client_group_ref = :ref")
            .param("ref", ref.value)
            .query { rs, _ -> SessionId(rs.getString("id")) }
            .single()
    }

    @Transactional
    override fun <M : Message> append(sessionId: SessionId, messages: List<M>): List<M> {
        val known = jdbcClient.sql("SELECT 1 FROM sessions WHERE id = :id").param("id", sessionId.value).query().optionalValue().isPresent
        if (!known) return emptyList()
        return messages.filter { message ->
            jdbcClient.sql(
                """
                INSERT INTO messages (id, session_id, role, authored_at, text, answers)
                VALUES (:id, :sessionId, :role, :authoredAt, :text, :answers)
                ON CONFLICT (id) DO NOTHING
                """.trimIndent(),
            )
                .param("id", message.id.value.toString())
                .param("sessionId", sessionId.value)
                .param("role", role(message))
                .param("authoredAt", encodeInstant(message.authoredAt))
                .param("text", message.text)
                .param("answers", (message as? AssistantMessage)?.answers?.joinToString(" ") { it.value.toString() })
                .update() == 1
        }
    }

    private fun role(message: Message): String = when (message) {
        is UserMessage -> "USER"
        is AssistantMessage -> "ASSISTANT"
    }

    private fun ResultSet.toMessage(): Message {
        val id = MessageId(UUID.fromString(getString("id")))
        val authoredAt = decodeInstant(getLong("authored_at"))
        val text = getString("text")
        return when (val role = getString("role")) {
            "USER" -> UserMessage(id, authoredAt, text)
            "ASSISTANT" -> AssistantMessage(
                id,
                authoredAt,
                text,
                getString("answers").split(" ").filter { it.isNotEmpty() }.map { MessageId(UUID.fromString(it)) },
            )
            else -> error("Unknown message role: $role")
        }
    }
}
