package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.domain.audit.AuditExport
import community.flock.personalassistant.domain.audit.AuditPage
import community.flock.personalassistant.domain.context.OpenPage
import community.flock.personalassistant.domain.model.Page
import community.flock.personalassistant.domain.notebook.SessionLog
import org.slf4j.LoggerFactory
import org.springframework.stereotype.Service

/** The pages the user reads outside a Session, rendered from the store on every read (ADR 0008). */
@Service
class PageService(
    private val sessions: SessionRepository,
    private val facts: FactStore,
    private val threads: ThreadStore,
) {
    fun notebook(): String {
        val all = sessions.all()
        return SessionLog.render(
            all,
            facts.findByMessages(all.flatMap { session -> session.messages.map { it.id } }),
            threads.all().associateBy { it.id },
        )
    }

    /** The Audit Export: every Session, Thread and Subject as linked pages, inferred and superseded Facts included. */
    fun audit(): List<AuditPage> {
        val all = sessions.all()
        val stored = facts.findByMessages(all.flatMap { session -> session.messages.map { it.id } })
        return AuditExport.render(all, stored, threads.all().associateBy { it.id })
            .also { log.debug("rendered audit export pages={} sessions={} facts={}", it.size, all.size, stored.size) }
    }

    /** The page as it reads now. Null when no Audit page has the title any more. */
    fun render(page: Page): OpenPage? =
        when (page) {
            Page.Notebook -> OpenPage("the Notebook's Session log", notebook())
            is Page.Audit -> audit().find { it.title == page.title }?.let { OpenPage("the Audit page \"${it.title}\"", it.markdown) }
        }

    companion object {
        // Threat model, logging requirement 1: identifiers, counts and timings only. Never text.
        private val log = LoggerFactory.getLogger(PageService::class.java)
    }
}
