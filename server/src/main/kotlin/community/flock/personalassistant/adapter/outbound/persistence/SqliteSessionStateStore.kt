package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.application.port.outbound.SessionStateStore
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.SessionId
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.stereotype.Repository
import org.springframework.transaction.annotation.Transactional
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue

@Repository
class SqliteSessionStateStore(private val jdbcClient: JdbcClient) : SessionStateStore {
    private val json = JsonMapper.builder().addModule(kotlinModule()).build()

    @Transactional(readOnly = true)
    override fun find(sessionId: SessionId): SessionState? =
        jdbcClient.sql("SELECT * FROM session_states WHERE session_id = :sessionId")
            .param("sessionId", sessionId.value)
            .query { rs, _ ->
                SessionState(
                    intent = rs.getString("intent"),
                    language = rs.getString("language"),
                    constraints = json.readValue(rs.getString("constraints")),
                    decisions = json.readValue(rs.getString("decisions")),
                    openQuestions = json.readValue(rs.getString("open_questions")),
                    removedConstraints = json.readValue(rs.getString("removed_constraints")),
                )
            }
            .optional()
            .orElse(null)

    @Transactional
    override fun save(sessionId: SessionId, state: SessionState) {
        jdbcClient.sql(
            """
            INSERT INTO session_states (session_id, intent, language, constraints, removed_constraints, decisions, open_questions)
            VALUES (:sessionId, :intent, :language, :constraints, :removedConstraints, :decisions, :openQuestions)
            ON CONFLICT (session_id) DO UPDATE SET
                intent = excluded.intent, language = excluded.language, constraints = excluded.constraints,
                removed_constraints = excluded.removed_constraints, decisions = excluded.decisions, open_questions = excluded.open_questions
            """.trimIndent(),
        )
            .param("sessionId", sessionId.value)
            .param("intent", state.intent)
            .param("language", state.language)
            .param("constraints", json.writeValueAsString(state.constraints))
            .param("removedConstraints", json.writeValueAsString(state.removedConstraints))
            .param("decisions", json.writeValueAsString(state.decisions))
            .param("openQuestions", json.writeValueAsString(state.openQuestions))
            .update()
    }
}
