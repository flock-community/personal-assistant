package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.NotebookFolder
import community.flock.personalassistant.application.port.outbound.PageSources
import community.flock.personalassistant.application.port.outbound.PendingEdit
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.port.outbound.WrittenPage
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.notebook.NotebookPage
import community.flock.personalassistant.domain.notebook.NotebookPages
import community.flock.personalassistant.domain.notebook.PageEdit
import community.flock.personalassistant.domain.notebook.PageFile
import community.flock.personalassistant.domain.notebook.PagePrompts
import io.micrometer.observation.ObservationRegistry
import jakarta.annotation.PreDestroy
import org.slf4j.LoggerFactory
import org.springframework.boot.context.event.ApplicationReadyEvent
import org.springframework.context.event.EventListener
import org.springframework.stereotype.Service
import java.time.Clock
import java.time.Duration
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.concurrent.Callable
import java.util.concurrent.Executors

/** Published after an Extraction ran, so the Notebook follows the Facts and settles a Page edit it read back. */
data object FactsChanged

/**
 * The Notebook (ADR 0025): pages the model writes from their Page sources, kept in the [folder]. An update reads the
 * user's Page edits back as Messages, writes again each page whose sources changed, deletes each page with no sources
 * left, and rewrites the index and appends to the log. Without a [folder] the Notebook is off.
 */
@Service
class NotebookService(
    private val sessions: SessionRepository,
    private val facts: FactStore,
    private val threads: ThreadStore,
    private val sources: PageSources,
    private val model: ModelGateway,
    private val replies: ReplyService,
    private val clock: Clock,
    private val folder: NotebookFolder?,
    private val observations: ObservationRegistry,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    // Updates run one at a time, so an update that read the Facts earlier never writes over a newer one.
    private val writer = Executors.newSingleThreadExecutor(Thread.ofVirtual().name("notebook").factory())

    /** The Notebook for reading outside Obsidian: the pages as last written or read back, links shown as page names. */
    fun read(): String {
        if (folder == null) return "# Notebook\n\nThe Notebook is off. Set `notebook.path` to a folder, such as an Obsidian vault, and the assistant keeps it there.\n"
        val pages = sources.all()
        if (pages.isEmpty()) return "# Notebook\n\nNo pages yet. The assistant writes them from what you tell it.\n"
        return "# Notebook\n" + pages.joinToString("") { page -> "\n" + PageFile.readable(page.content).lines().joinToString("\n") { if (it.startsWith("#")) "#$it" else it } + "\n" }
    }

    @EventListener
    fun onFactsChanged(event: FactsChanged) = updateInBackground()

    fun updateInBackground() {
        writer.execute(::updateNow)
    }

    /** Updates the Notebook and returns when it is written, so a Fact erased before the call is on no page. */
    @EventListener(ApplicationReadyEvent::class)
    fun update() {
        writer.submit(Callable(::updateNow)).get()
    }

    @PreDestroy
    fun stop() {
        writer.shutdown()
    }

    private fun updateNow() {
        val started = Instant.now()
        try {
            val folder = folder
            if (folder == null) {
                // A page kept before the Notebook was turned off can still hold an erased Fact.
                sources.all().filter { it.fromSourcesOnly }.forEach { sources.delete(it.path) }
                return
            }
            observations.step("notebook.update") { step -> Update(folder, clock.instant()).run().forEach { (key, value) -> step.count(key, value) } }
        } catch (e: Exception) {
            // Only the type: a path or message can name a Thread, and logs hold no Personal Data.
            log.warn("Notebook update failed after {} ms: {}; it runs again at the next change", Duration.between(started, Instant.now()).toMillis(), e.javaClass.name)
        }
    }

    private inner class Update(private val folder: NotebookFolder, private val now: Instant) {
        private val entries = mutableListOf<String>()
        private val written = sources.all().associateBy { it.path }.toMutableMap()
        private val missing = mutableSetOf<String>()
        private val counts = mutableMapOf("read" to 0, "written" to 0, "deleted" to 0, "held" to 0, "failed" to 0, "foreign" to 0)

        fun run(): Map<String, Int> {
            readEditsBack()
            val all = sessions.all()
            val planned = NotebookPages.plan(facts.findByMessages(all.flatMap { session -> session.messages.map { it.id } }), threads.all().associateBy { it.id })
            planned.forEach { write(it, planned) }
            val plannedPaths = planned.map { it.path }.toSet()
            written.values.filter { it.path !in plannedPaths }.forEach(::remove)
            val kept = written.keys + NotebookPages.INDEX + NotebookPages.LOG
            folder.owned().filter { it !in kept }.forEach(folder::delete)
            folder.read(NotebookPages.INDEX).let { folder.write(NotebookPages.INDEX, PageFile.index(planned.filter { it.path in written }), it) }
            appendToLog()
            log.debug("notebook updated pages={} {}", written.size, counts)
            return counts
        }

        /** A changed page is a Page edit: it goes to a Session as a Message, and the page waits for its Extraction. */
        private fun readEditsBack() {
            written.values.toList().forEach { page ->
                val onDisk = folder.read(page.path)
                when {
                    onDisk == null -> {
                        missing += page.path
                        written[page.path] = page.copy(sourceHash = null).also(sources::save)
                    }
                    onDisk == page.content -> Unit
                    !PageFile.isOwned(onDisk) -> {
                        sources.delete(page.path)
                        written.remove(page.path)
                        entries += "left ${link(page)} to you: it no longer carries the owned-by line"
                    }
                    else -> {
                        val edit = PageEdit.between(page.content, onDisk)
                        val pending = if (edit.isEmpty) page.pendingEdit else readBack(page.title, edit)
                        written[page.path] = page.copy(content = onDisk, pendingEdit = pending).also(sources::save)
                        if (!edit.isEmpty) entries += "read your edit of ${link(page)} back".also { counts.merge("read", 1, Int::plus) }
                    }
                }
            }
        }

        private fun readBack(title: String, edit: PageEdit): PendingEdit {
            val sessionId = editSession()
            val message = UserMessage(MessageId.mint(), now, edit.message(title))
            sessions.append(sessionId, listOf(message))
            replies.replyTo(sessionId, listOf(message))
            return PendingEdit(sessionId, message.id)
        }

        /** One Session a day takes the Page edits, so the user sees them and the replies to them in one place. */
        private fun editSession(): SessionId {
            val day = DAY.format(now)
            val id = sessions.open(Session(SessionId.mint(), now, ClientGroupRef("notebook-edits-$day"), emptyList()))
            if (sessions.find(id)?.isClosed != true) return id
            return sessions.open(Session(SessionId.mint(), now, ClientGroupRef("notebook-edits-$day-${now.toEpochMilli()}"), emptyList()))
        }

        private fun write(page: NotebookPage, planned: List<NotebookPage>) {
            val last = written[page.path]
            if (last != null && !last.fromSourcesOnly && last.pendingEdit?.let(::settled) == false) {
                counts.merge("held", 1, Int::plus)
                return
            }
            if (last != null && last.sourceHash == page.sourceHash) {
                if (last.pendingEdit != null) written[page.path] = last.copy(pendingEdit = null).also(sources::save)
                return
            }
            if (last == null && folder.read(page.path)?.let(PageFile::isOwned) == false) {
                counts.merge("foreign", 1, Int::plus)
                return
            }
            val current = last?.takeUnless { it.fromSourcesOnly }?.content?.let(PageFile::body)
            val body =
                try {
                    observations.step("model.page", "sources" to page.sources.size) { model.writePage(PagePrompts.build(page, planned, current)) }
                } catch (e: RuntimeException) {
                    log.warn("Notebook page failed: {}; it is written at the next update", e.javaClass.name)
                    counts.merge("failed", 1, Int::plus)
                    if (last?.fromSourcesOnly == true) remove(last)
                    return
                }
            val content = PageFile.page(page, body, now)
            val expected = if (last == null || page.path in missing) null else last.content
            if (!folder.write(page.path, content, expected)) {
                if (last?.fromSourcesOnly == true) {
                    // The user changed the page while it was written; Erase and Correct still win, after the edit is read back.
                    folder.read(page.path)?.takeIf(PageFile::isOwned)?.let { onDisk ->
                        PageEdit.between(last.content, onDisk).takeUnless { it.isEmpty }?.let { readBack(page.title, it) }
                        folder.write(page.path, content, onDisk)
                    } ?: return remove(last)
                } else {
                    return
                }
            }
            written[page.path] = WrittenPage(page.path, page.title, content, page.sourceHash, page.sources.map { it.id }).also(sources::save)
            counts.merge("written", 1, Int::plus)
            entries += "wrote ${page.link}"
        }

        private fun remove(page: WrittenPage) {
            if (!page.fromSourcesOnly && page.pendingEdit?.let(::settled) == false) return
            folder.delete(page.path)
            sources.delete(page.path)
            written.remove(page.path)
            counts.merge("deleted", 1, Int::plus)
            entries += "removed ${page.title}"
        }

        private fun appendToLog() {
            if (entries.isEmpty()) return
            val existing = folder.read(NotebookPages.LOG)
            val base = existing?.takeIf(PageFile::isOwned) ?: PageFile.emptyLog()
            folder.write(NotebookPages.LOG, base.trimEnd('\n') + "\n" + entries.joinToString("") { PageFile.logEntry(now, it) }, existing)
        }

        private fun link(page: WrittenPage) = "[[${page.path.removeSuffix(".md")}|${page.title}]]"

        /** The Extraction of the Message a Page edit was read back as has run, or never will. */
        private fun settled(edit: PendingEdit): Boolean {
            val session = sessions.find(edit.sessionId) ?: return true
            if (session.messages.none { it.id == edit.messageId }) return true
            val reply = session.messages.filterIsInstance<AssistantMessage>().firstOrNull { edit.messageId in it.answers } ?: return false
            return sessions.pendingExtractions().none { it.replyId == reply.id }
        }
    }

    private companion object {
        val DAY: DateTimeFormatter = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)
    }
}
