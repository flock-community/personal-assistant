package community.flock.personalassistant.domain.notebook

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/**
 * The Notebook's Session log page (ADR 0008): a template over Facts. No model writes it.
 * Only asserted and confirmed Facts render.
 */
object SessionLog {
    private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)
    private val TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm").withZone(ZoneOffset.UTC)

    fun render(
        sessions: List<Session>,
        facts: List<Fact>,
        threads: Map<ThreadId, Thread>,
    ): String {
        val factsByMessage = facts.filter { it.provenance != Provenance.INFERRED }.groupBy { it.messageId }
        return buildString {
            append("# Session log\n")
            sessions.sortedByDescending { it.openedAt }.forEach { session ->
                val thread = session.threadId?.let(threads::get)?.name ?: "No thread"
                append("\n## ${DAY.format(session.openedAt)} · $thread\n\n")
                append("Opened ${TIME.format(session.openedAt)}")
                session.closedAt?.let { append(", closed ${TIME.format(it)}") }
                append(".\n")
                val sessionFacts = session.messages.flatMap { factsByMessage[it.id].orEmpty() }
                if (sessionFacts.isNotEmpty()) append("\n")
                sessionFacts.forEach { fact ->
                    append("- ${DAY.format(fact.validFrom)}: ${fact.statement}")
                    fact.validTo?.let { append(" (superseded ${DAY.format(it)})") }
                    append("\n")
                }
            }
        }
    }
}
