package community.flock.personalassistant.domain.notebook

import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/** One file of the Notebook export. [path] is relative to the export folder. */
data class ExportFile(
    val path: String,
    val content: String,
)

/**
 * The Notebook rendered for a folder the user opens in Obsidian (ADR 0023). Each page gets YAML frontmatter that names
 * its type and ids and carries [OWNED_BY], the line by which the writer knows the file is one it may overwrite or delete.
 * The frontmatter holds no model-written text, so it never needs quoting.
 */
object NotebookExport {
    const val OWNED_BY = "owned-by: personal-assistant"

    private val UPDATED = DateTimeFormatter.ofPattern("yyyy-MM-dd'T'HH:mm").withZone(ZoneOffset.UTC)

    private const val NOTICE =
        "> [!info] Rendered from the Notebook\n" +
            "> The personal assistant writes this page again whenever the Notebook changes. An edit here is overwritten and never read back. To change what it holds, say so in a Session."

    fun files(pages: List<NotebookPage>): List<ExportFile> = pages.map { ExportFile(it.path, file(it)) }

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

    private fun file(page: NotebookPage) = buildString {
        append("---\n")
        append("type: ${page.type.label}\n")
        when (page.type) {
            PageType.INDEX -> Unit
            PageType.THREAD, PageType.RELATION -> page.ids.forEach { append("id: $it\n") }
            PageType.LEXICON -> page.ids.forEach { append("thread: $it\n") }
            PageType.SESSION_LOG -> {
                page.day?.let { append("date: $it\n") }
                append("sessions:\n")
                page.ids.forEach { append("  - $it\n") }
            }
        }
        page.updated?.let { append("updated: ${UPDATED.format(it)}\n") }
        append("$OWNED_BY\n")
        append("---\n\n")
        append("$NOTICE\n\n")
        append(page.markdown)
    }
}
