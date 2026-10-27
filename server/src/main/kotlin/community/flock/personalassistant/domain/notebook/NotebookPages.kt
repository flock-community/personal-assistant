package community.flock.personalassistant.domain.notebook

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import java.security.MessageDigest

enum class PageKind(val label: String) {
    ABOUT("about"),
    THREAD("thread"),
    LEXICON("lexicon"),
    RELATION("relation"),
}

/**
 * One page of the Notebook the model writes (ADR 0025), and the Facts it is written from: its Page sources. [path]
 * places it in the vault, and other pages link to it as [link]. [id] is the Thread or Relation it is about.
 */
data class NotebookPage(
    val path: String,
    val title: String,
    val kind: PageKind,
    val id: String?,
    val sources: List<Fact>,
) {
    val link get() = "[[${path.removeSuffix(".md")}|$title]]"

    /** Changes when a source is added, erased, corrected or superseded, and only then: the page is written again. */
    val sourceHash: String
        get() =
            MessageDigest.getInstance("SHA-256")
                .digest(sources.sortedBy { it.id.value }.joinToString("\n") { "${it.id.value}|${it.validFrom}|${it.validTo}|${it.provenance}|${it.statement}" }.toByteArray())
                .joinToString("") { "%02x".format(it) }
}

/**
 * Which pages the Notebook has and which Facts each one is written from: a page about the user for the Facts outside any
 * Thread, a page and a Lexicon page per Thread, and a page per Relation. A page with no sources does not exist. Only
 * asserted and confirmed Facts are sources: an Inference never leaves the conversation.
 */
object NotebookPages {
    const val INDEX = "index.md"
    const val LOG = "log.md"

    fun plan(facts: List<Fact>, threads: Map<ThreadId, Thread>): List<NotebookPage> {
        val shown = facts.filter { it.provenance != Provenance.INFERRED }.sortedBy { it.validFrom }
        val titles = titles(threads.values.sortedBy { it.name.lowercase() })
        val about = NotebookPage("About you.md", "About you", PageKind.ABOUT, null, shown.filter { it.subject == Subject.User && it.threadId == null })
        val threadPages =
            titles.flatMap { (id, title) ->
                val ofThread = shown.filter { it.threadId == id }
                listOf(
                    NotebookPage("Threads/$title.md", title, PageKind.THREAD, id.value.toString(), ofThread.filter { it.part != ModelPart.TERM }),
                    NotebookPage("Lexicon/Lexicon of $title.md", "Lexicon of $title", PageKind.LEXICON, id.value.toString(), ofThread.filter { it.part == ModelPart.TERM }),
                )
            }
        val relationPages =
            shown.map { it.subject }.filterIsInstance<Subject.Relation>().distinct().sortedBy { it.id.value }.map { relation ->
                val title = "Relation ${relation.id.value.toString().take(8)}"
                NotebookPage("Relations/$title.md", title, PageKind.RELATION, relation.id.value.toString(), shown.filter { it.subject == relation })
            }
        return (listOf(about) + threadPages + relationPages).filter { it.sources.isNotEmpty() }
    }

    /**
     * A Thread name is written by the model and becomes a file name and a link: characters that would end a link,
     * leave the folder or hide the file go. Names that are then the same, ignoring case, keep the start of their id.
     */
    private fun titles(threads: List<Thread>): Map<ThreadId, String> {
        val safe =
            threads.associate { thread ->
                thread.id to thread.name.replace(UNSAFE, " ").replace(Regex("\\s+"), " ").trim().trimStart('.').trim().ifEmpty { "Thread" }
            }
        val clashes = safe.values.groupingBy { it.lowercase() }.eachCount()
        return safe.mapValues { (id, title) -> if (clashes.getValue(title.lowercase()) > 1) "$title ${id.value.toString().take(8)}" else title }
    }

    private val UNSAFE = Regex("""[\[\]#|^\\/:*"<>?\n\r\t]""")
}
