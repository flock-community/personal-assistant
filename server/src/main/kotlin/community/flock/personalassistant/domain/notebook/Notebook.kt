package community.flock.personalassistant.domain.notebook

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.notebook.SessionLog.DAY
import community.flock.personalassistant.domain.notebook.SessionLog.NO_THREAD
import community.flock.personalassistant.domain.notebook.SessionLog.line
import community.flock.personalassistant.domain.notebook.SessionLog.rendered
import java.time.Instant

enum class PageType(val label: String) {
    INDEX("index"),
    THREAD("thread"),
    LEXICON("lexicon"),
    RELATION("relation"),
    SESSION_LOG("session-log"),
}

/**
 * One page of the Notebook. [path] places it in a folder and other pages link to it as `[[path|title]]`. [ids] are the
 * Thread, Relation or Sessions it shows. [updated] is the latest time a Fact or Session on it changed, so the page reads
 * the same every time it is rendered from the same Facts. [day] is the day a Session log page covers.
 */
data class NotebookPage(
    val path: String,
    val title: String,
    val type: PageType,
    val ids: List<String>,
    val updated: Instant?,
    val markdown: String,
    val day: String? = null,
) {
    val link get() = "[[${path.removeSuffix(".md")}|$title]]"
}

/**
 * The Notebook as linked pages (ADR 0008): an index, one page per Thread, a Lexicon page per Thread, one page per
 * Relation, and the Session log split by day. Templates over Facts; no model writes them, and only asserted and
 * confirmed Facts render. The first page is the index.
 */
object Notebook {
    fun pages(
        sessions: List<Session>,
        facts: List<Fact>,
        threads: Map<ThreadId, Thread>,
    ): List<NotebookPage> = Pages(sessions, rendered(facts).sortedBy { it.validFrom }, threads).all()

    private class Pages(
        val sessions: List<Session>,
        val facts: List<Fact>,
        threadById: Map<ThreadId, Thread>,
    ) {
        private val threads = threadById.values.sortedBy { it.name.lowercase() }
        private val threadTitles = titles(threads)
        private val relations = facts.map { it.subject }.filterIsInstance<Subject.Relation>().distinct().sortedBy { it.id.value }
        private val days = sessions.groupBy { DAY.format(it.openedAt) }.toSortedMap(reverseOrder())

        private val threadPages = threads.associate { it.id to threadPage(it) }
        private val lexiconPages = threads.associate { it.id to lexiconPage(it) }
        private val relationPages = relations.associateWith { relationPage(it) }
        private val dayPages = days.mapValues { (day, daySessions) -> dayPage(day, daySessions) }

        fun all(): List<NotebookPage> =
            listOf(index()) + threads.flatMap { listOf(threadPages.getValue(it.id), lexiconPages.getValue(it.id)) } + relationPages.values + dayPages.values

        private fun index(): NotebookPage {
            val parts = threadPages.values + lexiconPages.values + relationPages.values + dayPages.values
            return NotebookPage(INDEX, "Notebook", PageType.INDEX, emptyList(), parts.mapNotNull { it.updated }.maxOrNull(), buildString {
                append("# Notebook\n\n## Threads\n\n")
                if (threads.isEmpty()) append("None.\n")
                threads.forEach { append("- ${threadPages.getValue(it.id).link} · ${lexiconPages.getValue(it.id).link}\n") }
                append("\n## Relations\n\n")
                if (relations.isEmpty()) append("None.\n")
                relationPages.values.forEach { append("- ${it.link}\n") }
                append("\n## Session log\n\n")
                if (dayPages.isEmpty()) append("None.\n")
                dayPages.values.forEach { append("- ${it.link}\n") }
            })
        }

        private fun threadPage(thread: Thread): NotebookPage {
            val title = threadTitles.getValue(thread.id)
            val shown = facts.filter { it.threadId == thread.id && it.part != ModelPart.TERM }
            val used = sessions.filter { session -> session.threadId == thread.id || session.messages.any { m -> shown.any { it.messageId == m.id } } }
            val usedDays = used.map { DAY.format(it.openedAt) }.distinct().sortedDescending()
            return NotebookPage("Threads/$title.md", title, PageType.THREAD, listOf(thread.id.value.toString()), updated(shown, used), buildString {
                append("# $title\n\nLexicon: [[Lexicon/Lexicon of $title|Lexicon of $title]]\n")
                factSections(shown) { relationLink(it.subject) }
                append("\n## Sessions\n\n")
                if (usedDays.isEmpty()) append("None.\n")
                usedDays.forEach { append("- ${dayLink(it)}\n") }
            })
        }

        private fun lexiconPage(thread: Thread): NotebookPage {
            val title = "Lexicon of ${threadTitles.getValue(thread.id)}"
            val terms = facts.filter { it.threadId == thread.id && it.part == ModelPart.TERM }
            return NotebookPage("Lexicon/$title.md", title, PageType.LEXICON, listOf(thread.id.value.toString()), updated(terms), buildString {
                append("# $title\n\nThread: ${threadLink(thread.id)}\n")
                factSections(terms) { null }
            })
        }

        private fun relationPage(relation: Subject.Relation): NotebookPage {
            val title = relationTitle(relation)
            val about = facts.filter { it.subject == relation }
            return NotebookPage("Relations/$title.md", title, PageType.RELATION, listOf(relation.id.value.toString()), updated(about), buildString {
                append("# $title\n")
                factSections(about) { threadLink(it.threadId) }
            })
        }

        private fun dayPage(day: String, daySessions: List<Session>): NotebookPage {
            val messageIds = daySessions.flatMap { session -> session.messages.map { it.id } }.toSet()
            val dayFacts = facts.filter { it.messageId in messageIds }
            val sections = SessionLog.sections(daySessions, dayFacts, { relationLink(it.subject) }) { threadLink(it) }
            return NotebookPage("Session log/Session log $day.md", "Session log $day", PageType.SESSION_LOG, daySessions.sortedBy { it.openedAt }.map { it.id.value }, updated(dayFacts, daySessions), "# Session log $day\n$sections", day)
        }

        private fun StringBuilder.factSections(shown: List<Fact>, suffix: (Fact) -> String?) {
            val (current, superseded) = shown.partition { it.validTo == null }
            append("\n## Current\n\n")
            if (current.isEmpty()) append("None.\n")
            current.forEach { append("${line(it, suffix(it))}\n") }
            append("\n## Superseded\n\n")
            if (superseded.isEmpty()) append("None.\n")
            superseded.forEach { append("${line(it, suffix(it))}\n") }
        }

        private fun updated(shown: List<Fact>, shownSessions: List<Session> = emptyList()): Instant? =
            (shown.flatMap { listOfNotNull(it.validFrom, it.validTo) } + shownSessions.flatMap { listOfNotNull(it.openedAt, it.closedAt) }).maxOrNull()

        private fun threadLink(id: ThreadId?): String = id?.let(threadTitles::get)?.let { "[[Threads/$it|$it]]" } ?: NO_THREAD

        private fun relationLink(subject: Subject): String? =
            (subject as? Subject.Relation)?.let(::relationTitle)?.let { "[[Relations/$it|$it]]" }

        private fun dayLink(day: String) = "[[Session log/Session log $day|Session log $day]]"

        private fun relationTitle(relation: Subject.Relation) = "Relation ${relation.id.value.toString().take(8)}"
    }

    private const val INDEX = "Notebook.md"

    /**
     * A Thread name is written by the model and becomes a file name and a link: characters that would end a link,
     * leave the folder or hide the file go. Names that are then the same, ignoring case, keep the start of their id.
     */
    private fun titles(threads: List<Thread>): Map<ThreadId, String> {
        val safe = threads.associate { thread ->
            thread.id to thread.name.replace(UNSAFE, " ").replace(Regex("\\s+"), " ").trim().trimStart('.').trim().ifEmpty { "Thread" }
        }
        val clashes = safe.values.groupingBy { it.lowercase() }.eachCount()
        return safe.mapValues { (id, title) -> if (clashes.getValue(title.lowercase()) > 1) "$title ${id.value.toString().take(8)}" else title }
    }

    private val UNSAFE = Regex("""[\[\]#|^\\/:*"<>?\n\r\t]""")
}
