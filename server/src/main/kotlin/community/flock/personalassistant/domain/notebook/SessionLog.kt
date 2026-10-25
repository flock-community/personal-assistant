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
    internal val DAY: DateTimeFormatter = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)
    private val TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm").withZone(ZoneOffset.UTC)

    fun render(
        sessions: List<Session>,
        facts: List<Fact>,
        threads: Map<ThreadId, Thread>,
    ): String = "# Session log\n" + sections(sessions, facts) { id -> id?.let(threads::get)?.name ?: NO_THREAD }

    internal const val NO_THREAD = "No thread"

    /** One section per Session, newest first, headed by its day and [threadLabel]. */
    internal fun sections(
        sessions: List<Session>,
        facts: List<Fact>,
        factSuffix: (Fact) -> String? = { null },
        threadLabel: (ThreadId?) -> String,
    ): String {
        val factsByMessage = rendered(facts).groupBy { it.messageId }
        return buildString {
            sessions.sortedByDescending { it.openedAt }.forEach { session ->
                append("\n## ${DAY.format(session.openedAt)} · ${threadLabel(session.threadId)}\n\n")
                append("Opened ${TIME.format(session.openedAt)}")
                session.closedAt?.let { append(", closed ${TIME.format(it)}") }
                append(".\n")
                val sessionFacts = session.messages.flatMap { factsByMessage[it.id].orEmpty() }
                if (sessionFacts.isNotEmpty()) append("\n")
                sessionFacts.forEach { append("${line(it, factSuffix(it))}\n") }
            }
        }
    }

    /** The Facts a Notebook page may show: an inferred Fact appears in the Audit Export only. */
    internal fun rendered(facts: List<Fact>): List<Fact> = facts.filter { it.provenance != Provenance.INFERRED }

    internal fun line(fact: Fact, suffix: String? = null): String = buildString {
        append("- ${DAY.format(fact.validFrom)}: ${fact.statement}")
        fact.validTo?.let { append(" (superseded ${DAY.format(it)})") }
        suffix?.let { append(" · $it") }
    }
}
