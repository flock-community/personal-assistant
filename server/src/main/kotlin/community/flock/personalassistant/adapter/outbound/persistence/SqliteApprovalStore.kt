package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.ApprovalStore
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.ApprovalStatus
import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.connector.StandingApproval
import community.flock.personalassistant.domain.connector.ToolCall
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.connector.ToolKind
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import org.springframework.transaction.annotation.Transactional
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.sql.ResultSet
import java.time.Instant
import java.util.UUID

@Repository
class SqliteApprovalStore(private val jdbcClient: JdbcClient) : ApprovalStore {
    private val json = JsonMapper.builder().addModule(kotlinModule()).build()

    @Transactional
    override fun save(approval: PendingApproval) {
        jdbcClient.sql(
            """
            INSERT INTO approvals (id, session_id, connector, tool, kind, offered, call_id, model_tool, arguments, arguments_hash,
                                   answers, reply_id, exchanges, requested_at, status)
            VALUES (:id, :sessionId, :connector, :tool, :kind, :offered, :callId, :modelTool, :arguments, :argumentsHash,
                    :answers, :replyId, :exchanges, :requestedAt, :status)
            """.trimIndent(),
        )
            .param("id", approval.id.value.toString())
            .param("sessionId", approval.sessionId.value)
            .param("connector", approval.connector)
            .param("tool", approval.tool)
            .param("kind", approval.kind.name)
            .param("offered", approval.offered.joinToString(" ") { it.name })
            .param("callId", approval.call.id)
            .param("modelTool", approval.call.name)
            .param("arguments", approval.call.arguments)
            .param("argumentsHash", approval.argumentsHash)
            .param("answers", approval.answers.joinToString(" ") { it.value.toString() })
            .param("replyId", approval.replyId.value.toString())
            .param("exchanges", json.writeValueAsString(approval.exchanges.map(StoredExchange::of)))
            .param("requestedAt", encodeInstant(approval.requestedAt))
            .param("status", approval.status.name)
            .update()
    }

    @Transactional(readOnly = true)
    override fun find(id: ApprovalId): PendingApproval? =
        jdbcClient.sql("SELECT * FROM approvals WHERE id = :id").param("id", id.value.toString()).query { rs, _ -> rs.toApproval() }.optional().orElse(null)

    @Transactional(readOnly = true)
    override fun pending(): List<PendingApproval> = list("status = 'PENDING'")

    @Transactional
    override fun answer(id: ApprovalId, choice: ApprovalChoice, reason: String?, at: Instant): Boolean =
        jdbcClient.sql(
            """
            UPDATE approvals SET status = :status, choice = :choice, reason = :reason, answered_at = :at
            WHERE id = :id AND status = 'PENDING'
            """.trimIndent(),
        )
            .param("id", id.value.toString())
            .param("status", if (choice == ApprovalChoice.DENY) ApprovalStatus.DENIED.name else ApprovalStatus.ALLOWED.name)
            .param("choice", choice.name)
            .param("reason", reason)
            .param("at", encodeInstant(at))
            .update() == 1

    @Transactional
    override fun withdrawPending(sessionId: SessionId): List<PendingApproval> {
        val withdrawn = pending().filter { it.sessionId == sessionId }
        withdrawn.forEach { approval ->
            // A withdrawn request is never continued, so what it holds of earlier calls is of no use and goes with it.
            jdbcClient.sql("UPDATE approvals SET status = 'WITHDRAWN', exchanges = '[]', progress = NULL, result = NULL WHERE id = :id AND status = 'PENDING'")
                .param("id", approval.id.value.toString())
                .update()
        }
        return withdrawn
    }

    @Transactional(readOnly = true)
    override fun answeredNotResumed(): List<PendingApproval> = list("status IN ('ALLOWED', 'DENIED') AND resumed = 0")

    @Transactional(readOnly = true)
    override fun withdrawnNotTold(sessionId: SessionId): List<PendingApproval> =
        list("status = 'WITHDRAWN' AND told = 0").filter { it.sessionId == sessionId }

    @Transactional
    override fun recordResult(id: ApprovalId, result: String) {
        jdbcClient.sql("UPDATE approvals SET result = :result WHERE id = :id").param("id", id.value.toString()).param("result", result).update()
    }

    @Transactional
    override fun recordProgress(id: ApprovalId, exchanges: List<ToolExchange>) {
        jdbcClient.sql("UPDATE approvals SET progress = :progress WHERE id = :id")
            .param("id", id.value.toString())
            .param("progress", json.writeValueAsString(exchanges.map(StoredExchange::of)))
            .update()
    }

    @Transactional
    override fun eraseContent(sessionId: SessionId, connector: String, tool: String, arguments: String) {
        val modelTool = "${connector}_$tool"
        fun blanked(stored: String?): String? =
            stored?.let {
                json.writeValueAsString(
                    json.readValue<List<StoredExchange>>(it).map { exchange ->
                        if (exchange.name == modelTool && exchange.arguments == arguments) exchange.copy(arguments = "{}", result = "", connectorContent = false) else exchange
                    },
                )
            }

        val rows = jdbcClient.sql("SELECT id, connector, tool, arguments, status, resumed, result, exchanges, progress FROM approvals WHERE session_id = :sessionId")
            .param("sessionId", sessionId.value)
            .query { rs, _ ->
                ErasableRow(rs.getString("id"), rs.getString("connector") == connector && rs.getString("tool") == tool && rs.getString("arguments") == arguments, rs.getString("status"), rs.getInt("resumed") == 1, rs.getString("result"), rs.getString("exchanges"), rs.getString("progress"))
            }
            .list()
        rows.forEach { row ->
            jdbcClient.sql("UPDATE approvals SET result = :result, exchanges = :exchanges, progress = :progress, arguments = CASE WHEN :clearArguments THEN '{}' ELSE arguments END WHERE id = :id")
                .param("id", row.id)
                .param("result", if (row.own) null else row.result)
                .param("exchanges", blanked(row.exchanges))
                .param("progress", blanked(row.progress))
                .param("clearArguments", row.own && (row.resumed || row.status == "WITHDRAWN"))
                .update()
        }
    }

    private data class ErasableRow(val id: String, val own: Boolean, val status: String, val resumed: Boolean, val result: String?, val exchanges: String, val progress: String?)

    @Transactional
    override fun endSessionApprovals(sessionId: SessionId) {
        jdbcClient.sql("DELETE FROM standing_approvals WHERE session_id = :sessionId").param("sessionId", sessionId.value).update()
    }

    @Transactional
    override fun markResumed(id: ApprovalId) {
        jdbcClient.sql("UPDATE approvals SET resumed = 1, result = NULL, exchanges = '[]', progress = NULL WHERE id = :id").param("id", id.value.toString()).update()
    }

    @Transactional
    override fun markTold(ids: List<ApprovalId>) {
        ids.forEach { jdbcClient.sql("UPDATE approvals SET told = 1, exchanges = '[]' WHERE id = :id").param("id", it.value.toString()).update() }
    }

    @Transactional
    override fun grant(approval: StandingApproval): StandingApproval {
        jdbcClient.sql(
            "INSERT OR IGNORE INTO standing_approvals (id, connector, tool, session_id, granted_at) VALUES (:id, :connector, :tool, :sessionId, :grantedAt)",
        )
            .param("id", approval.id.value.toString())
            .param("connector", approval.connector)
            .param("tool", approval.tool)
            .param("sessionId", approval.sessionId?.value)
            .param("grantedAt", encodeInstant(approval.grantedAt))
            .update()
        return checkNotNull(standingIn(approval.connector, approval.tool, approval.sessionId))
    }

    @Transactional(readOnly = true)
    override fun standing(connector: String, tool: String, sessionId: SessionId): StandingApproval? =
        standingIn(connector, tool, null) ?: standingIn(connector, tool, sessionId)

    @Transactional(readOnly = true)
    override fun standingAlways(): List<StandingApproval> =
        jdbcClient.sql("SELECT * FROM standing_approvals WHERE session_id IS NULL ORDER BY rowid").query { rs, _ -> rs.toStanding() }.list()

    @Transactional
    override fun revokeAlways(id: ApprovalId): StandingApproval? {
        val standing = standingAlways().find { it.id == id } ?: return null
        jdbcClient.sql("DELETE FROM standing_approvals WHERE id = :id").param("id", id.value.toString()).update()
        return standing
    }

    private fun standingIn(connector: String, tool: String, sessionId: SessionId?): StandingApproval? =
        jdbcClient.sql("SELECT * FROM standing_approvals WHERE connector = :connector AND tool = :tool AND COALESCE(session_id, '') = :sessionId")
            .param("connector", connector)
            .param("tool", tool)
            .param("sessionId", sessionId?.value.orEmpty())
            .query { rs, _ -> rs.toStanding() }
            .optional()
            .orElse(null)

    private fun list(where: String): List<PendingApproval> =
        jdbcClient.sql("SELECT * FROM approvals WHERE $where ORDER BY rowid").query { rs, _ -> rs.toApproval() }.list()

    private fun ResultSet.toStanding() =
        StandingApproval(
            id = ApprovalId(UUID.fromString(getString("id"))),
            connector = getString("connector"),
            tool = getString("tool"),
            sessionId = getString("session_id")?.let(::SessionId),
            grantedAt = decodeInstant(getLong("granted_at")),
        )

    private fun ResultSet.toApproval() =
        PendingApproval(
            id = ApprovalId(UUID.fromString(getString("id"))),
            sessionId = SessionId(getString("session_id")),
            connector = getString("connector"),
            tool = getString("tool"),
            kind = ToolKind.valueOf(getString("kind")),
            offered = getString("offered").split(" ").filter { it.isNotEmpty() }.map(ApprovalChoice::valueOf).toSet(),
            call = ToolCall(getString("call_id"), getString("model_tool"), getString("arguments")),
            argumentsHash = getString("arguments_hash"),
            answers = getString("answers").split(" ").filter { it.isNotEmpty() }.map { MessageId(UUID.fromString(it)) },
            replyId = MessageId(UUID.fromString(getString("reply_id"))),
            exchanges = json.readValue<List<StoredExchange>>(getString("exchanges")).map { it.toExchange() },
            requestedAt = decodeInstant(getLong("requested_at")),
            status = ApprovalStatus.valueOf(getString("status")),
            choice = getString("choice")?.let(ApprovalChoice::valueOf),
            reason = getString("reason"),
            result = getString("result"),
            resumed = getInt("resumed") == 1,
            progress = getString("progress")?.let { stored -> json.readValue<List<StoredExchange>>(stored).map { it.toExchange() } },
        )

    private data class StoredExchange(val id: String, val name: String, val arguments: String, val result: String, val connectorContent: Boolean) {
        fun toExchange() = ToolExchange(ToolCall(id, name, arguments), result, connectorContent)

        companion object {
            fun of(exchange: ToolExchange) =
                StoredExchange(exchange.call.id, exchange.call.name, exchange.call.arguments, exchange.result, exchange.connectorContent)
        }
    }
}
