package community.flock.personalassistant.connector.gmail

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.putJsonArray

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

data class Label(
    val id: String,
    val name: String,
    val type: String,
)

data class LabelChange(
    val messageId: String,
    val added: List<String>,
    val removed: List<String>,
)

// Raised for arguments we rejected ourselves. Its message is fixed text and is the only exception message shown to the client.
class InvalidArguments(
    message: String,
) : RuntimeException(message)

class GmailApiException(
    val status: Int,
) : RuntimeException("Gmail answered HTTP $status")

// Gmail REST v1. GET: users.messages.list, users.messages.get and users.labels.list. POST: users.messages.modify, only to
// apply or remove labels that exist. Nothing else is called.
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

    fun listLabels(): List<Label> =
        (getJson("/gmail/v1/users/me/labels")["labels"] as? JsonArray)
            .orEmpty()
            .map {
                val label = it.jsonObject
                Label(
                    id = label["id"]?.jsonPrimitive?.content ?: error("a label without an id"),
                    name = label["name"]?.jsonPrimitive?.content ?: error("a label without a name"),
                    // A label that does not say it is a user label is treated as a system label, which modify_labels refuses.
                    type = label["type"]?.jsonPrimitive?.content ?: "system",
                )
            }

    // Names are resolved to ids first, and every check is made before the one POST is sent.
    fun modifyLabels(
        messageId: String,
        add: List<String>,
        remove: List<String>,
    ): LabelChange {
        if (!ID_PATTERN.matches(messageId)) throw InvalidArguments("message_id is not a Gmail message id")
        if (add.size > MAX_LABEL_NAMES || remove.size > MAX_LABEL_NAMES) throw InvalidArguments("add and remove take at most $MAX_LABEL_NAMES label names each")
        if (add.isEmpty() && remove.isEmpty()) throw InvalidArguments("add or remove must name at least one label")
        val known = listLabels().associateBy { it.name }
        fun resolve(names: List<String>): List<Label> =
            names.distinct().map { name ->
                val label = known[name] ?: throw InvalidArguments("a label name is not an existing label")
                if (label.type != "user" && label.name !in ALLOWED_SYSTEM_LABELS) throw InvalidArguments("a label name is a system label this tool does not change")
                label
            }
        val adding = resolve(add)
        val removing = resolve(remove)
        if (adding.map { it.id }.intersect(removing.map { it.id }.toSet()).isNotEmpty()) throw InvalidArguments("a label is both added and removed")
        val body =
            buildJsonObject {
                putJsonArray("addLabelIds") { adding.forEach { add(it.id) } }
                putJsonArray("removeLabelIds") { removing.forEach { add(it.id) } }
            }
        val response = http.postJson(baseUrl.trimEnd('/') + "/gmail/v1/users/me/messages/$messageId/modify", tokens.current(), body.toString())
        if (response.status != 200) throw GmailApiException(response.status)
        return LabelChange(messageId, adding.map { it.name }, removing.map { it.name })
    }

    private fun getJson(path: String): JsonObject {
        val response = http.get(baseUrl.trimEnd('/') + path, tokens.current())
        if (response.status != 200) throw GmailApiException(response.status)
        return Json.parseToJsonElement(response.body).jsonObject
    }

    companion object {
        const val MAX_BODY_CHARS = 30_000
        const val MAX_LABEL_NAMES = 5

        // The system labels modify_labels may change. INBOX, TRASH, SPAM, SENT and DRAFT are left out, so this tool cannot archive or delete.
        val ALLOWED_SYSTEM_LABELS = setOf("STARRED", "IMPORTANT", "UNREAD")
        private val ID_PATTERN = Regex("[A-Za-z0-9_-]{1,64}")
    }
}
