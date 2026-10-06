package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.DisclosureStore
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import org.springframework.transaction.annotation.Transactional
import java.util.UUID

@Repository
class SqliteDisclosureStore(private val jdbcClient: JdbcClient) : DisclosureStore {
    @Transactional
    override fun save(disclosure: Disclosure) {
        jdbcClient.sql(
            """
            INSERT INTO disclosures (id, session_id, reply_id, connector, tool, arguments, approval_id, choice, disclosed_at)
            VALUES (:id, :sessionId, :replyId, :connector, :tool, :arguments, :approvalId, :choice, :disclosedAt)
            """.trimIndent(),
        )
            .param("id", disclosure.id.toString())
            .param("sessionId", disclosure.sessionId.value)
            .param("replyId", disclosure.replyId.value.toString())
            .param("connector", disclosure.connector)
            .param("tool", disclosure.tool)
            .param("arguments", disclosure.arguments)
            .param("approvalId", disclosure.approvalId.value.toString())
            .param("choice", disclosure.choice.name)
            .param("disclosedAt", encodeInstant(disclosure.disclosedAt))
            .update()
    }

    @Transactional(readOnly = true)
    override fun all(): List<Disclosure> =
        jdbcClient.sql("SELECT * FROM disclosures ORDER BY rowid DESC")
            .query { rs, _ ->
                Disclosure(
                    id = UUID.fromString(rs.getString("id")),
                    sessionId = SessionId(rs.getString("session_id")),
                    replyId = MessageId(UUID.fromString(rs.getString("reply_id"))),
                    connector = rs.getString("connector"),
                    tool = rs.getString("tool"),
                    arguments = rs.getString("arguments"),
                    approvalId = ApprovalId(UUID.fromString(rs.getString("approval_id"))),
                    choice = ApprovalChoice.valueOf(rs.getString("choice")),
                    disclosedAt = decodeInstant(rs.getLong("disclosed_at")),
                )
            }
            .list()

    @Transactional(readOnly = true)
    override fun existsFor(approvalId: ApprovalId): Boolean =
        jdbcClient.sql("SELECT 1 FROM disclosures WHERE approval_id = :approvalId LIMIT 1")
            .param("approvalId", approvalId.value.toString())
            .query()
            .listOfRows()
            .isNotEmpty()
}
