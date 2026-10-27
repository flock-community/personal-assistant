package community.flock.personalassistant.domain.notebook

import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/**
 * A Notebook page as a file in the vault (ADR 0025): YAML frontmatter that names its kind and id and carries [OWNED_BY],
 * the line by which the folder knows the file is one it may write or delete, then a notice, then the body. The
 * frontmatter holds no model-written text, so it never needs quoting.
 */
object PageFile {
    const val OWNED_BY = "owned-by: personal-assistant"

    private val MINUTE = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm").withZone(ZoneOffset.UTC)
    private val UPDATED = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm").withZone(ZoneOffset.UTC)
    private val LINK = Regex("""\[\[([^\]|]+)\|([^\]]+)]]""")

    private const val NOTICE_START = "> [!info] Written by the personal assistant"
    private const val NOTICE =
        "$NOTICE_START\n" +
            "> The assistant writes this page again when the Facts behind it change. It reads your edits back as a Message in a Session, and keeps them in the next version."
    private const val INDEX_NOTICE = "$NOTICE_START\n> The assistant writes this page again at each update. An edit here is not kept."
    private const val LOG_NOTICE = "$NOTICE_START\n> The assistant adds a line here at each update. It names pages, never what they say."

    fun page(page: NotebookPage, body: String, at: Instant) = buildString {
        append("---\ntype: ${page.kind.label}\n")
        page.id?.let { append("id: $it\n") }
        append("sources: ${page.sources.size}\n")
        append("updated: ${UPDATED.format(at)}\n")
        append("$OWNED_BY\n---\n\n$NOTICE\n\n")
        append(stripFrontmatter(body).trim())
        append("\n")
    }

    /** The index: every page, by kind. No model writes it. */
    fun index(pages: List<NotebookPage>) = buildString {
        append("---\ntype: index\n$OWNED_BY\n---\n\n$INDEX_NOTICE\n\n# Notebook\n")
        listOf("About you" to PageKind.ABOUT, "Threads" to PageKind.THREAD, "Lexicons" to PageKind.LEXICON, "Relations" to PageKind.RELATION).forEach { (heading, kind) ->
            append("\n## $heading\n\n")
            val ofKind = pages.filter { it.kind == kind }
            if (ofKind.isEmpty()) append("None.\n")
            ofKind.forEach { append("- ${it.link}\n") }
        }
        append("\nWhat changed, and when: [[log|Log]]\n")
    }

    /** An empty log. Entries are only appended to it, and they name pages, never what a page says. */
    fun emptyLog() = "---\ntype: log\n$OWNED_BY\n---\n\n$LOG_NOTICE\n\n# Log\n"

    fun logEntry(at: Instant, entry: String) = "- ${MINUTE.format(at)} · $entry\n"

    /** True when [content] starts with frontmatter that holds [OWNED_BY]. */
    fun isOwned(content: String): Boolean = isOwned(content.lineSequence())

    fun isOwned(lines: Sequence<String>): Boolean {
        val iterator = lines.iterator()
        if (!iterator.hasNext() || iterator.next() != "---") return false
        for (line in iterator) {
            if (line == "---") return false
            if (line == OWNED_BY) return true
        }
        return false
    }

    /** What the page says: the file without its frontmatter and the notice. */
    fun body(content: String): String {
        val lines = stripFrontmatter(content).trimStart('\n').lines()
        val withoutNotice = if (lines.firstOrNull() == NOTICE_START) lines.dropWhile { it.startsWith(">") } else lines
        return withoutNotice.joinToString("\n").trim()
    }

    /** The body for reading outside Obsidian: a link shows its page name. */
    fun readable(content: String) = LINK.replace(body(content)) { it.groupValues[2] }

    private fun stripFrontmatter(content: String): String {
        if (!content.startsWith("---\n")) return content
        val end = content.indexOf("\n---\n", 3)
        return if (end < 0) content else content.substring(end + 5)
    }
}
