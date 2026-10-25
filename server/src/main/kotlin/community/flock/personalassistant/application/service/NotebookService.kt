package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.NotebookFolder
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.domain.notebook.Notebook
import community.flock.personalassistant.domain.notebook.NotebookExport
import community.flock.personalassistant.domain.notebook.NotebookPage
import community.flock.personalassistant.domain.notebook.SessionLog
import jakarta.annotation.PreDestroy
import org.slf4j.LoggerFactory
import org.springframework.boot.context.event.ApplicationReadyEvent
import org.springframework.context.event.EventListener
import org.springframework.stereotype.Service
import java.time.Duration
import java.time.Instant
import java.util.concurrent.Callable
import java.util.concurrent.Executors

/**
 * The Notebook, computed over the stored Facts on each read (ADR 0008), and its export to a folder (ADR 0023). Without
 * a [folder] the export does nothing.
 */
@Service
class NotebookService(
    private val sessions: SessionRepository,
    private val facts: FactStore,
    private val threads: ThreadStore,
    private val folder: NotebookFolder?,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    // Exports run one at a time, so an export that read the Facts earlier never writes over a newer one.
    private val writer = Executors.newSingleThreadExecutor(Thread.ofVirtual().name("notebook-export").factory())

    fun sessionLog(): String {
        val all = sessions.all()
        return SessionLog.render(all, facts.findByMessages(all.flatMap { session -> session.messages.map { it.id } }), threads.all().associateBy { it.id })
    }

    fun pages(): List<NotebookPage> {
        val all = sessions.all()
        return Notebook.pages(all, facts.findByMessages(all.flatMap { session -> session.messages.map { it.id } }), threads.all().associateBy { it.id })
    }

    /** Renders the Notebook to the folder after the Facts changed, and returns before it is written. */
    fun exportInBackground() {
        if (folder != null) writer.execute(::exportNow)
    }

    /** Renders the Notebook to the folder and returns when it is written, so a Fact erased before the call is gone from it. */
    @EventListener(ApplicationReadyEvent::class)
    fun export() {
        if (folder != null) writer.submit(Callable(::exportNow)).get()
    }

    @PreDestroy
    fun stop() {
        writer.shutdown()
    }

    private fun exportNow() {
        val started = Instant.now()
        try {
            val write = checkNotNull(folder).replace(NotebookExport.files(pages()))
            log.debug(
                "notebook exported written={} deleted={} unchanged={} foreign={} tookMs={}",
                write.written,
                write.deleted,
                write.unchanged,
                write.foreign,
                Duration.between(started, Instant.now()).toMillis(),
            )
            if (write.foreign > 0) log.warn("Notebook export left out {} pages whose path holds a file it did not write", write.foreign)
        } catch (e: Exception) {
            // Only the type: a path or message can name a Thread, and logs hold no Personal Data.
            log.warn("Notebook export failed after {} ms: {}; it runs again at the next change", Duration.between(started, Instant.now()).toMillis(), e.javaClass.name)
        }
    }
}
