package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.PendingExtraction
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Page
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
                    intent = rs.getString("intent"),
                    closedAt = rs.getObject("closed_at")?.let { decodeInstant(it as Long) },
                    page = page(rs.getString("page_kind"), rs.getString("page_title")),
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
    override fun all(): List<Session> =
        jdbcClient.sql("SELECT id FROM sessions").query { rs, _ -> SessionId(rs.getString("id")) }.list().mapNotNull(::find)

    /** Stores the thread, intent and close time of the changed session. Messages change only through [append]. */
    @Transactional
    override fun update(id: SessionId, change: (Session) -> Session): Session? {
        val changed = change(find(id) ?: return null)
        jdbcClient.sql("UPDATE sessions SET thread_id = :threadId, intent = :intent, closed_at = :closedAt WHERE id = :id")
            .param("id", id.value)
            .param("threadId", changed.threadId?.value?.toString())
            .param("intent", changed.intent)
            .param("closedAt", changed.closedAt?.let(::encodeInstant))
            .update()
        return changed
    }

    @Transactional
    override fun open(session: Session): SessionId {
        jdbcClient.sql(
            """
            INSERT INTO sessions (id, opened_at, client_group_ref, page_kind, page_title)
            VALUES (:id, :openedAt, :clientGroupRef, :pageKind, :pageTitle)
            ON CONFLICT (client_group_ref) DO NOTHING
            """.trimIndent(),
        )
            .param("id", session.id.value)
            .param("openedAt", encodeInstant(session.openedAt))
            .param("clientGroupRef", session.clientGroupRef?.value)
            .param("pageKind", session.page?.let(::pageKind))
            .param("pageTitle", (session.page as? Page.Audit)?.title)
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
                INSERT INTO messages (id, session_id, role, authored_at, text, answers, recalled)
                VALUES (:id, :sessionId, :role, :authoredAt, :text, :answers, :recalled)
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
            SELECT m.session_id, m.id FROM pending_extractions p JOIN messages m ON m.id = p.reply_id
            ORDER BY m.rowid
            """.trimIndent(),
        )
            .query { rs, _ -> PendingExtraction(SessionId(rs.getString("session_id")), MessageId(UUID.fromString(rs.getString("id")))) }
            .list()

    @Transactional
    override fun extractionDone(replyId: MessageId) {
        jdbcClient.sql("DELETE FROM pending_extractions WHERE reply_id = :replyId")
            .param("replyId", replyId.value.toString())
            .update()
    }

    private fun pageKind(page: Page): String = when (page) {
        Page.Notebook -> "NOTEBOOK"
        is Page.Audit -> "AUDIT"
    }

    private fun page(kind: String?, title: String?): Page? = when (kind) {
        null -> null
        "NOTEBOOK" -> Page.Notebook
        "AUDIT" -> Page.Audit(checkNotNull(title) { "An Audit page without a title" })
        else -> error("Unknown page kind: $kind")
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
                getString("recalled").split(" ").filter { it.isNotEmpty() }.map { FactId(UUID.fromString(it)) },
            )
            else -> error("Unknown message role: $role")
        }
    }
}
