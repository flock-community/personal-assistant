package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.api.endpoint.CloseSession
import community.flock.personalassistant.api.endpoint.GetAudit
import community.flock.personalassistant.api.endpoint.GetNotebook
import community.flock.personalassistant.api.endpoint.GetSession
import community.flock.personalassistant.api.endpoint.ListSessions
import community.flock.personalassistant.api.endpoint.OpenSession
import community.flock.personalassistant.api.endpoint.PostMessages
import community.flock.personalassistant.api.model.AuditExport
import community.flock.personalassistant.api.model.AuditPage
import community.flock.personalassistant.api.model.Notebook
import community.flock.personalassistant.api.model.Problem
import community.flock.personalassistant.application.port.inbound.SendMessagesResult
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.service.NotebookService
import community.flock.personalassistant.application.service.SessionService
import community.flock.personalassistant.domain.model.Session
import org.springframework.web.bind.annotation.RestController
import java.time.format.DateTimeParseException

@RestController
class SessionController(
    private val sessions: SessionService,
    private val threads: ThreadStore,
    private val notebook: NotebookService,
) : PostMessages.Handler,
    OpenSession.Handler,
    ListSessions.Handler,
    GetSession.Handler,
    CloseSession.Handler,
    GetNotebook.Handler,
    GetAudit.Handler {
    override suspend fun openSession(request: OpenSession.Request): OpenSession.Response<*> =
        sessions.open(request.body.onboarding).let { OpenSession.Response200(it.toDto(threadName(it), sessions.recalledFacts(it))) }

    override suspend fun postMessages(request: PostMessages.Request): PostMessages.Response<*> {
        val invalidFields = request.body.validate()
        if (invalidFields.isNotEmpty()) {
            return PostMessages.Response400(Problem("invalid-fields", invalidFields.joinToString()))
        }
        val command =
            try {
                request.body.toDomain()
            } catch (e: DateTimeParseException) {
                return PostMessages.Response400(Problem("invalid-authored-at", e.message))
            }
        return when (val result = sessions.send(command)) {
            is SendMessagesResult.Accepted -> PostMessages.Response200(result.toDto())
            is SendMessagesResult.ClosedSession ->
                PostMessages.Response400(Problem("session-closed", "Session ${result.sessionId.value} is closed"))
            is SendMessagesResult.UnknownSession ->
                PostMessages.Response400(Problem("unknown-session", "No session with id ${result.sessionId.value}"))
        }
    }

    override suspend fun listSessions(request: ListSessions.Request): ListSessions.Response<*> {
        val names = threads.all().associate { it.id to it.name }
        return ListSessions.Response200(sessions.list().map { it.toDto(it.threadId?.let(names::get)) })
    }

    override suspend fun getSession(request: GetSession.Request): GetSession.Response<*> =
        sessions.get(request.path.id.toDomain())
            ?.let { GetSession.Response200(it.toDto(threadName(it), sessions.recalledFacts(it))) }
            ?: GetSession.Response404(Problem("session-not-found", null))

    override suspend fun closeSession(request: CloseSession.Request): CloseSession.Response<*> =
        sessions.close(request.path.id.toDomain())
            ?.let { CloseSession.Response200(it.toDto(threadName(it), sessions.recalledFacts(it))) }
            ?: CloseSession.Response404(Problem("session-not-found", null))

    override suspend fun getNotebook(request: GetNotebook.Request): GetNotebook.Response<*> =
        GetNotebook.Response200(Notebook(notebook.sessionLog()))

    override suspend fun getAudit(request: GetAudit.Request): GetAudit.Response<*> =
        GetAudit.Response200(AuditExport(sessions.audit().map { AuditPage(it.path, it.title, it.markdown) }))

    private fun threadName(session: Session) = session.threadId?.let(threads::find)?.name
}
