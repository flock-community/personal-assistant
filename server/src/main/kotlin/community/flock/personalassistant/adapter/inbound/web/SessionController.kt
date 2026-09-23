package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.api.endpoint.GetSession
import community.flock.personalassistant.api.endpoint.PostMessages
import community.flock.personalassistant.api.model.Problem
import community.flock.personalassistant.application.port.inbound.GetSessionUseCase
import community.flock.personalassistant.application.port.inbound.SendMessagesResult
import community.flock.personalassistant.application.port.inbound.SendMessagesUseCase
import org.springframework.web.bind.annotation.RestController
import java.time.format.DateTimeParseException

@RestController
class SessionController(
    private val sendMessages: SendMessagesUseCase,
    private val getSession: GetSessionUseCase,
) : PostMessages.Handler,
    GetSession.Handler {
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
        return when (val result = sendMessages.send(command)) {
            is SendMessagesResult.Accepted -> PostMessages.Response200(result.toDto())
            is SendMessagesResult.UnknownSession ->
                PostMessages.Response400(Problem("unknown-session", "No session with id ${result.sessionId.value}"))
        }
    }

    override suspend fun getSession(request: GetSession.Request): GetSession.Response<*> =
        getSession.get(request.path.id.toDomain())
            ?.let { GetSession.Response200(it.toDto()) }
            ?: GetSession.Response404(Problem("session-not-found", null))
}
