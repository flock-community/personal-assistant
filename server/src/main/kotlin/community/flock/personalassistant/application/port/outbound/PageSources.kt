package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId

/**
 * A Notebook page as the assistant last wrote it or last read it back, and its Page sources (ADR 0023). [sourceHash]
 * is null when the page is due to be written again. [fromSourcesOnly] is set when a source was erased or corrected:
 * [content] can still hold the wording that is gone, so the next version is written from the sources alone.
 * [pendingEdit] is the Message a Page edit was read back as, while its Extraction has not run.
 */
data class WrittenPage(
    val path: String,
    val title: String,
    val content: String,
    val sourceHash: String?,
    val sources: List<FactId>,
    val fromSourcesOnly: Boolean = false,
    val pendingEdit: PendingEdit? = null,
)

data class PendingEdit(val sessionId: SessionId, val messageId: MessageId)

interface PageSources {
    fun all(): List<WrittenPage>

    /** Replaces the page at its path. Throws when a source does not exist. */
    fun save(page: WrittenPage)

    fun delete(path: String)

    /** The pages with the Fact among their sources. */
    fun citing(factId: FactId): List<String>

    /**
     * Takes the Facts out of the sources of every page that cites them and marks those pages to be written again from
     * their sources alone. Erase calls it before it destroys a Fact; Correct, before it rewrites one. Returns the pages.
     */
    fun release(factIds: Collection<FactId>): List<String>
}
