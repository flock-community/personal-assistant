package community.flock.personalassistant.connector.gmail

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

data class MessageSummary(
    val id: String,
    val from: String,
    val subject: String,
    val date: String,
    val snippet: String,
)

data class MessageDetail(
    val id: String,
    val from: String,
    val to: String,
    val subject: String,
    val date: String,
    val body: String,
    val truncated: Boolean,
)

// Raised for arguments we rejected ourselves. Its message is fixed text and is the only exception message shown to the client.
class InvalidArguments(
    message: String,
) : RuntimeException(message)

class GmailApiException(
    val status: Int,
) : RuntimeException("Gmail answered HTTP $status")

// Read-only Gmail REST v1: users.messages.list and users.messages.get. Nothing else is called.
class GmailApi(
    private val baseUrl: String,
    private val tokens: AccessTokenSource,
    private val http: HttpTransport,
) {
    fun search(
        query: String,
        maxResults: Int,
    ): List<MessageSummary> {
        val listing = getJson("/gmail/v1/users/me/messages?q=${encode(query)}&maxResults=$maxResults")
        return (listing["messages"] as? JsonArray)
            .orEmpty()
            .map { it.jsonObject["id"]!!.jsonPrimitive.content }
            .filter { ID_PATTERN.matches(it) }
            .map { id ->
                val message = getJson("/gmail/v1/users/me/messages/$id?format=metadata&metadataHeaders=From&metadataHeaders=Subject&metadataHeaders=Date")
                val payload = message["payload"]?.jsonObject ?: JsonObject(emptyMap())
                MessageSummary(
                    id = id,
                    from = MessageText.header(payload, "From"),
                    subject = MessageText.header(payload, "Subject"),
                    date = MessageText.header(payload, "Date"),
                    snippet = message["snippet"]?.jsonPrimitive?.content.orEmpty(),
                )
            }
    }

    fun get(id: String): MessageDetail {
        if (!ID_PATTERN.matches(id)) throw InvalidArguments("id is not a Gmail message id")
        val payload = getJson("/gmail/v1/users/me/messages/$id?format=full")["payload"]?.jsonObject ?: JsonObject(emptyMap())
        val body = MessageText.body(payload)
        return MessageDetail(
            id = id,
            from = MessageText.header(payload, "From"),
            to = MessageText.header(payload, "To"),
            subject = MessageText.header(payload, "Subject"),
            date = MessageText.header(payload, "Date"),
            body = body.take(MAX_BODY_CHARS),
            truncated = body.length > MAX_BODY_CHARS,
        )
    }

    private fun getJson(path: String): JsonObject {
        val response = http.get(baseUrl.trimEnd('/') + path, tokens.current())
        if (response.status != 200) throw GmailApiException(response.status)
        return Json.parseToJsonElement(response.body).jsonObject
    }

    companion object {
        const val MAX_BODY_CHARS = 30_000
        private val ID_PATTERN = Regex("[A-Za-z0-9_-]{1,64}")
    }
}
