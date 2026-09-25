package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.ListedSession
import community.flock.personalassistant.application.port.outbound.PendingExtraction
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.ThreadId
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
                    threadId = rs.getString("thread_id")?.let { ThreadId(UUID.fromString(it)) },
                    closedAt = rs.getObject("closed_at")?.let { decodeInstant(it as Long) },
                    title = rs.getString("title"),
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

    @Transactional(readOnly = true)
    override fun listed(): List<ListedSession> =
        jdbcClient.sql(
            """
            SELECT * FROM sessions s WHERE EXISTS (SELECT 1 FROM messages m WHERE m.session_id = s.id AND m.role = 'USER')
            ORDER BY s.opened_at DESC
            """.trimIndent(),
        )
            .query { rs, _ ->
                ListedSession(
                    id = SessionId(rs.getString("id")),
                    openedAt = decodeInstant(rs.getLong("opened_at")),
                    closedAt = rs.getObject("closed_at")?.let { decodeInstant(it as Long) },
                    threadId = rs.getString("thread_id")?.let { ThreadId(UUID.fromString(it)) },
                    title = rs.getString("title"),
                )
            }
            .list()

    @Transactional(readOnly = true)
    override fun all(): List<Session> =
        jdbcClient.sql("SELECT id FROM sessions").query { rs, _ -> SessionId(rs.getString("id")) }.list().mapNotNull(::find)

    /** Stores the thread, title and close time of the changed session. Messages change only through [append]. */
    @Transactional
    override fun update(id: SessionId, change: (Session) -> Session): Session? {
        val changed = change(find(id) ?: return null)
        jdbcClient.sql("UPDATE sessions SET thread_id = :threadId, closed_at = :closedAt, title = :title WHERE id = :id")
            .param("id", id.value)
            .param("title", changed.title)
            .param("threadId", changed.threadId?.value?.toString())
            .param("closedAt", changed.closedAt?.let(::encodeInstant))
            .update()
        return changed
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
                INSERT INTO messages (id, session_id, role, authored_at, text, answers, recalled, braindump)
                VALUES (:id, :sessionId, :role, :authoredAt, :text, :answers, :recalled, :braindump)
                ON CONFLICT (id) DO NOTHING
                """.trimIndent(),
            )
                .param("id", message.id.value.toString())
                .param("sessionId", sessionId.value)
                .param("role", role(message))
                .param("authoredAt", encodeInstant(message.authoredAt))
                .param("text", message.text)
                .param("answers", (message as? AssistantMessage)?.answers?.joinToString(" ") { it.value.toString() })
                .param("recalled", (message as? AssistantMessage)?.recalled?.joinToString(" ") { it.value.toString() })
                .param("braindump", (message as? UserMessage)?.braindump == true)
                .update() == 1
        }
    }

    @Transactional
    override fun appendReply(sessionId: SessionId, reply: AssistantMessage) {
        if (append(sessionId, listOf(reply)).isEmpty()) return
        jdbcClient.sql("INSERT INTO pending_extractions (reply_id) VALUES (:replyId)")
            .param("replyId", reply.id.value.toString())
            .update()
    }

    @Transactional(readOnly = true)
    override fun pendingExtractions(): List<PendingExtraction> =
        jdbcClient.sql(
            """
            SELECT m.session_id, m.id, p.chunks_done FROM pending_extractions p JOIN messages m ON m.id = p.reply_id
            ORDER BY m.rowid
            """.trimIndent(),
        )
            .query { rs, _ -> PendingExtraction(SessionId(rs.getString("session_id")), MessageId(UUID.fromString(rs.getString("id"))), rs.getInt("chunks_done")) }
            .list()

    @Transactional
    override fun chunkExtracted(replyId: MessageId) {
        jdbcClient.sql("UPDATE pending_extractions SET chunks_done = chunks_done + 1 WHERE reply_id = :replyId")
            .param("replyId", replyId.value.toString())
            .update()
    }

    @Transactional
    override fun extractionDone(replyId: MessageId) {
        jdbcClient.sql("DELETE FROM pending_extractions WHERE reply_id = :replyId")
            .param("replyId", replyId.value.toString())
            .update()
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
            "USER" -> UserMessage(id, authoredAt, text, getBoolean("braindump"))
            "ASSISTANT" -> AssistantMessage(
                id,
                authoredAt,
                text,
                getString("answers").split(" ").filter { it.isNotEmpty() }.map { MessageId(UUID.fromString(it)) },
                getString("recalled").split(" ").filter { it.isNotEmpty() }.map { FactId(UUID.fromString(it)) },
            )
            else -> error("Unknown message role: $role")
        }
    }
}
