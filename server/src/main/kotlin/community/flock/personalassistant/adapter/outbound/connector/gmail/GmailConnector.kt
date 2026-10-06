package community.flock.personalassistant.adapter.outbound.connector.gmail

import community.flock.personalassistant.application.port.outbound.Connector
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ConnectorTool
import community.flock.personalassistant.domain.connector.ToolKind
import io.modelcontextprotocol.kotlin.sdk.types.TextContent
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.slf4j.LoggerFactory
import java.time.Duration
import java.time.Instant

/**
 * Gmail (ADR 0022). The tool list is fixed here and is not read from the process: the process cannot offer the model a
 * tool this class does not name. Three tools are Lookups. Applying and removing labels is the one Outward Act, and it
 * does not offer ALWAYS (ADR 0020).
 */
class GmailConnector(private val process: ConnectorProcess) : Connector {
    private val log = LoggerFactory.getLogger(javaClass)

    override val name = "gmail"

    override val tools =
        listOf(
            ConnectorTool(
                name = SEARCH_MESSAGES,
                description = "Search the user's Gmail with Gmail search syntax. Returns id, from, subject, date and snippet per hit.",
                parametersSchema =
                    """{"type":"object","properties":{"query":{"type":"string","description":"Gmail search query, for example: from:anna newer_than:7d"},"max_results":{"type":"integer","description":"Number of hits, 1 to 25. Default 10."}},"required":["query"]}""",
                kind = ToolKind.LOOKUP,
                choices = LOOKUP_CHOICES,
            ),
            ConnectorTool(
                name = GET_MESSAGE,
                description = "Read one Gmail message by id. Returns its headers and plain-text body.",
                parametersSchema = """{"type":"object","properties":{"id":{"type":"string","description":"Message id from search_messages"}},"required":["id"]}""",
                kind = ToolKind.LOOKUP,
                choices = LOOKUP_CHOICES,
            ),
            ConnectorTool(
                name = LIST_LABELS,
                description = "List the user's Gmail labels. Returns id, name and type (system or user) per label.",
                parametersSchema = """{"type":"object","properties":{}}""",
                kind = ToolKind.LOOKUP,
                choices = LOOKUP_CHOICES,
            ),
            ConnectorTool(
                name = MODIFY_LABELS,
                description = "Apply and remove existing Gmail labels on one message, by label name. User labels, STARRED, IMPORTANT and UNREAD are allowed. Cannot create labels, archive or delete.",
                parametersSchema =
                    """{"type":"object","properties":{"message_id":{"type":"string","description":"Message id from search_messages"},"add":{"type":"array","items":{"type":"string"},"description":"Names of labels to apply, at most 5"},"remove":{"type":"array","items":{"type":"string"},"description":"Names of labels to remove, at most 5"}},"required":["message_id"]}""",
                kind = ToolKind.OUTWARD_ACT,
                choices = OUTWARD_ACT_CHOICES,
            ),
        )

    override fun call(tool: String, arguments: String): String {
        val started = Instant.now()
        var ok = false
        try {
            val parsed = Json.parseToJsonElement(arguments.ifBlank { "{}" }) as? JsonObject ?: throw ConnectorCallFailed("The arguments are not a JSON object")
            val result = process.callTool(tool, parsed)
            val text = result.content.filterIsInstance<TextContent>().joinToString("") { it.text }
            if (result.isError == true) throw ConnectorCallFailed("The Connector reported an error")
            ok = true
            return text
        } finally {
            log.debug("connector call connector={} tool={} ok={} ms={}", name, tool, ok, Duration.between(started, Instant.now()).toMillis())
        }
    }

    private companion object {
        const val SEARCH_MESSAGES = "search_messages"
        const val GET_MESSAGE = "get_message"
        const val LIST_LABELS = "list_labels"
        const val MODIFY_LABELS = "modify_labels"
        val LOOKUP_CHOICES = setOf(ApprovalChoice.ONCE, ApprovalChoice.SESSION, ApprovalChoice.ALWAYS)
        val OUTWARD_ACT_CHOICES = setOf(ApprovalChoice.ONCE, ApprovalChoice.SESSION)
    }
}
