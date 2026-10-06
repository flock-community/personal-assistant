package community.flock.personalassistant.domain.audit

import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ConnectorExchangeMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.ThreadSummary
import community.flock.personalassistant.domain.model.UserMessage
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/** One page of the Audit Export. Other pages link to it as `[[title]]`; [path] places it in an Obsidian vault. */
data class AuditPage(
    val path: String,
    val title: String,
    val markdown: String,
)

/**
 * The Audit Export: every Session, Thread and Subject as linked Markdown pages, rendered by templates on read.
 * It hides nothing, so inferred and superseded Facts, the Thread summaries and every Disclosure render. The first page is the index.
 */
object AuditExport {
    private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)
    private val TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm").withZone(ZoneOffset.UTC)
    private const val NO_THREAD = "No thread"
    private const val DISCLOSURES = "Disclosures"

    fun render(
        sessions: List<Session>,
        facts: List<Fact>,
        threads: Map<ThreadId, Thread>,
        summaries: Map<ThreadId, ThreadSummary>,
        sessionStates: Map<SessionId, SessionState> = emptyMap(),
        disclosures: List<Disclosure> = emptyList(),
        exchanges: Map<MessageId, List<ConnectorExchangeMessage>> = emptyMap(),
    ): List<AuditPage> {
        val pages = Pages(sessions.sortedBy { it.openedAt }, facts.sortedBy { it.validFrom }, threads, summaries, sessionStates, disclosures.sortedBy { it.disclosedAt }, exchanges)
        return listOf(pages.index()) +
            pages.sessions.map { pages.sessionPage(it) } +
            pages.threads.map { pages.threadPage(it) } +
            pages.subjects.map { pages.subjectPage(it) } +
            listOfNotNull(pages.disclosuresPage())
    }

    private class Pages(
        val sessions: List<Session>,
        val facts: List<Fact>,
        private val threadById: Map<ThreadId, Thread>,
        private val summaries: Map<ThreadId, ThreadSummary>,
        private val sessionStates: Map<SessionId, SessionState>,
        private val disclosures: List<Disclosure>,
        private val exchanges: Map<MessageId, List<ConnectorExchangeMessage>>,
    ) {
        val threads = threadById.values.sortedBy { it.name.lowercase() }
        val subjects = listOf(Subject.User) + facts.map { it.subject }.filterIsInstance<Subject.Relation>().distinct()
        private val sessionByMessage = sessions.flatMap { session -> session.messages.map { it.id to session } }.toMap()
        private val factsByMessage = facts.groupBy { it.messageId }
        private val factById = facts.associateBy { it.id }

        fun index() =
            page("Index", "Index.md") {
                append("## Sessions (${sessions.size})\n\n")
                sessions.forEach { session ->
                    val statements = session.messages.sumOf { factsByMessage[it.id].orEmpty().size }
                    append("- ${link(title(session))} · ${threadName(session.threadId)} · Messages: ${session.messages.size} · Statements: $statements\n")
                }
                append("\n## Threads (${threads.size})\n\n")
                threads.forEach { thread ->
                    val (current, superseded) = facts.filter { it.threadId == thread.id }.partition { it.validTo == null }
                    append("- ${link(title(thread))} · current Facts: ${current.size} · superseded: ${superseded.size}\n")
                }
                append("\n## Subjects (${subjects.size})\n\n")
                subjects.forEach { subject -> append("- ${link(title(subject))} · Facts: ${facts.count { it.subject == subject }}\n") }
                if (disclosures.isNotEmpty()) append("\n## Disclosures (${disclosures.size})\n\n- ${link(DISCLOSURES)}\n")
            }

        fun sessionPage(session: Session) =
            page(title(session), "Sessions/${title(session)}.md") {
                append("Opened ${TIME.format(session.openedAt)}")
                session.closedAt?.let { append(", closed ${TIME.format(it)}") }
                append(".\n\nThread: ${threadLink(session.threadId)}\n")
                session.title?.let { append("\nTitle: $it\n") }
                sessionStates[session.id]?.intent?.let { append("\nIntent: $it\n") }
                session.messages.forEach { message ->
                    // An erased result is blank: nothing of it is left to show.
                    exchanges[message.id].orEmpty().filter { it.text.isNotBlank() }.forEach { append("\n## ${exchangeHeading(it)}\n\n${quote(it.text)}\n") }
                    append("\n## ${heading(message)}\n\n${TIME.format(message.authoredAt)}\n\n${quote(message.text)}\n\n")
                    when (message) {
                        is UserMessage -> factList("Statements:", "No Statements.", factsByMessage[message.id].orEmpty())
                        is ConnectorExchangeMessage -> Unit
                        is AssistantMessage -> {
                            factList("Recalled:", "Recalled nothing.", message.recalled.mapNotNull(factById::get))
                            disclosures.filter { it.replyId == message.id }.takeIf { it.isNotEmpty() }?.let { sent ->
                                append("\nSent out:\n\n")
                                sent.forEach { append("- ${disclosureLine(it)}\n") }
                            }
                        }
                    }
                }
            }

        fun threadPage(thread: Thread) =
            page(title(thread), "Threads/${title(thread)}.md") {
                append("## Thread summary\n\n")
                val summary = summaries[thread.id]
                if (summary == null) {
                    append("None.\n")
                } else {
                    append("${quote(summary.text)}\n\n")
                    factList("Made from:", "Made from no Facts.", facts.filter { it.id in summary.madeFrom })
                }
                val (current, superseded) = facts.filter { it.threadId == thread.id }.partition { it.validTo == null }
                append("\n## Current Facts\n\n")
                factLines(current)
                append("\n## Superseded Facts\n\n")
                factLines(superseded)
                append("\n## Sessions\n\n")
                val used = sessions.filter { session -> session.threadId == thread.id || session.messages.any { m -> factsByMessage[m.id].orEmpty().any { it.threadId == thread.id } } }
                if (used.isEmpty()) append("None.\n")
                used.forEach { append("- ${link(title(it))}\n") }
            }

        fun subjectPage(subject: Subject) =
            page(title(subject), "Subjects/${title(subject)}.md") {
                val about = facts.filter { it.subject == subject }
                if (about.isEmpty()) append("No Facts.\n")
                about.groupBy { it.threadId }.entries.forEachIndexed { i, (threadId, threadFacts) ->
                    if (i > 0) append("\n")
                    append("## ${threadName(threadId)}\n\n")
                    factLines(threadFacts)
                }
            }

        fun disclosuresPage() =
            disclosures.takeIf { it.isNotEmpty() }?.let {
                page(DISCLOSURES, "Disclosures.md") { it.forEach { disclosure -> append("- ${disclosureLine(disclosure)}\n") } }
            }

        private fun disclosureLine(disclosure: Disclosure) =
            "${TIME.format(disclosure.disclosedAt)} · ${disclosure.connector} ${disclosure.tool} · ${disclosure.arguments} · " +
                "${disclosure.choice.name.lowercase()} · ${messageLink(disclosure.replyId)}"

        private fun StringBuilder.factList(label: String, none: String, facts: List<Fact>) {
            if (facts.isEmpty()) {
                append("$none\n")
            } else {
                append("$label\n\n")
                factLines(facts)
            }
        }

        private fun StringBuilder.factLines(facts: List<Fact>) {
            if (facts.isEmpty()) append("None.\n")
            facts.forEach { append("- ${factLine(it)}\n") }
        }

        private fun factLine(fact: Fact): String {
            val interval = "${TIME.format(fact.validFrom)} – ${fact.validTo?.let(TIME::format) ?: "current"}"
            val provenance = if (fact.provenance == Provenance.INFERRED) "**inferred**" else fact.provenance.name.lowercase()
            return "$interval · $provenance · ${fact.statement} · ${messageLink(fact.messageId)} · ${threadLink(fact.threadId)}"
        }

        private fun messageLink(id: MessageId): String {
            val session = sessionByMessage[id] ?: return "Message ${id.value.toString().take(8)}"
            return link("${title(session)}#${heading(session.messages.first { it.id == id })}")
        }

        private fun threadLink(id: ThreadId?) = id?.let(threadById::get)?.let { link(title(it)) } ?: NO_THREAD

        private fun threadName(id: ThreadId?) = id?.let(threadById::get)?.name ?: NO_THREAD
    }

    private fun page(title: String, path: String, body: StringBuilder.() -> Unit) = AuditPage(path, title, buildString {
        append("# $title\n\n")
        body()
    })

    private fun title(session: Session) = "Session ${DAY.format(session.openedAt)} ${session.id.value.take(4)}"

    private fun title(thread: Thread) = "Thread ${linkSafe(thread.name)} ${thread.id.value.toString().take(4)}"

    private fun title(subject: Subject) =
        when (subject) {
            Subject.User -> "The user"
            is Subject.Relation -> "Relation ${subject.id.value.toString().take(4)}"
        }

    // The model's tool name is "<connector>_<tool>", and a Connector name has no underscore.
    private fun exchangeHeading(message: ConnectorExchangeMessage) = "Connector · ${message.exchange.call.name.replaceFirst('_', ' ')}"

    private fun heading(message: Message) =
        "${if (message is UserMessage) "User" else "Assistant"} · ${message.id.value.toString().take(8)}"

    private fun link(target: String) = "[[$target]]"

    private fun quote(text: String) = text.lines().joinToString("\n") { if (it.isEmpty()) ">" else "> $it" }

    // A Thread name is written by the model; these characters would end a link or a vault path early.
    private fun linkSafe(name: String) = name.replace(Regex("""[\[\]#|^\\/:]"""), " ")
}
