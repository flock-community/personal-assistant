package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.UserMessage
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/** [system] goes first as one system message; chat templates reject a system message after the first turn. */
data class Context(
    val system: String,
    val messages: List<Message>,
)

/**
 * ADR 0012, slice 1 subset: system framing, active Thread, recalled Facts, session state and turns.
 * The system part is rebuilt each turn, so it restates what the user wants now on every turn.
 * Throwaway: a message-count window stands in for token budgets until a TokenCounter exists.
 */
object ContextAssembler {
    const val MAX_TURNS = 40

    private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)

    fun assemble(
        thread: Thread?,
        recalled: List<Fact>,
        intent: String?,
        history: List<Message>,
        batch: List<UserMessage>,
    ): Context {
        val system =
            buildString {
                append(FRAMING)
                batch.lastOrNull()?.let { append("\n\nToday is ${DAY.format(it.authoredAt)}.") }
                thread?.let { append("\n\nActive thread: ${it.name}") }
                if (recalled.isNotEmpty()) {
                    append("\n\nRecords from earlier sessions, one per line (date · provenance · statement):")
                    recalled.forEach { append("\n${record(it)}") }
                }
                intent?.let { append("\n\nWhat the user wants now: $it") }
            }
        return Context(system, history.takeLast(MAX_TURNS) + batch)
    }

    fun record(fact: Fact) = "${DAY.format(fact.validFrom)} · ${fact.provenance.name.lowercase()} · ${fact.statement}"

    private val FRAMING =
        """
        You are a sparring partner. Question the user, push back, and help them reach their own conclusion.
        Records from earlier sessions are what the user said then. They can be out of date. Use them where they help.
        When you use a record, name it once with its date, so the user can correct it.
        """.trimIndent()
}
