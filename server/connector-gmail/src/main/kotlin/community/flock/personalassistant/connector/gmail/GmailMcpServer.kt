package community.flock.personalassistant.connector.gmail

import io.modelcontextprotocol.kotlin.sdk.server.Server
import io.modelcontextprotocol.kotlin.sdk.server.ServerOptions
import io.modelcontextprotocol.kotlin.sdk.types.CallToolRequest
import io.modelcontextprotocol.kotlin.sdk.types.CallToolResult
import io.modelcontextprotocol.kotlin.sdk.types.Implementation
import io.modelcontextprotocol.kotlin.sdk.types.ServerCapabilities
import io.modelcontextprotocol.kotlin.sdk.types.TextContent
import io.modelcontextprotocol.kotlin.sdk.types.ToolSchema
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.add
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import java.io.IOException
import java.time.Duration
import java.time.Instant

// The tool allow-list (ADR 0022). A tool that is not registered here does not exist for the MCP client.
class GmailMcpServer(
    private val gmail: GmailApi,
) {
    val server: Server =
        Server(
            serverInfo = Implementation(name = "connector-gmail", version = "0.1.0"),
            options = ServerOptions(capabilities = ServerCapabilities(tools = ServerCapabilities.Tools(listChanged = false))),
        ).apply {
            addTool(
                name = SEARCH_MESSAGES,
                description = "Search the user's Gmail with Gmail search syntax. Returns id, from, subject, date and snippet per hit.",
                inputSchema =
                    ToolSchema(
                        properties =
                            buildJsonObject {
                                putJsonObject("query") {
                                    put("type", "string")
                                    put("description", "Gmail search query, for example: from:anna newer_than:7d")
                                }
                                putJsonObject("max_results") {
                                    put("type", "integer")
                                    put("description", "Number of hits, 1 to $MAX_RESULTS. Default $DEFAULT_RESULTS.")
                                }
                            },
                        required = listOf("query"),
                    ),
            ) { request -> run(SEARCH_MESSAGES) { search(request) } }

            addTool(
                name = GET_MESSAGE,
                description = "Read one Gmail message by id. Returns its headers and plain-text body.",
                inputSchema =
                    ToolSchema(
                        properties =
                            buildJsonObject {
                                putJsonObject("id") {
                                    put("type", "string")
                                    put("description", "Message id from search_messages")
                                }
                            },
                        required = listOf("id"),
                    ),
            ) { request -> run(GET_MESSAGE) { get(request) } }

            addTool(
                name = LIST_LABELS,
                description = "List the user's Gmail labels. Returns id, name and type (system or user) per label.",
                inputSchema = ToolSchema(properties = buildJsonObject {}),
            ) { run(LIST_LABELS) { listLabels() } }

            addTool(
                name = MODIFY_LABELS,
                description =
                    "Apply and remove existing Gmail labels on one message, by label name. " +
                        "User labels, STARRED, IMPORTANT and UNREAD are allowed. Cannot create labels, archive or delete.",
                inputSchema =
                    ToolSchema(
                        properties =
                            buildJsonObject {
                                putJsonObject("message_id") {
                                    put("type", "string")
                                    put("description", "Message id from search_messages")
                                }
                                putJsonObject("add") {
                                    put("type", "array")
                                    putJsonObject("items") { put("type", "string") }
                                    put("description", "Names of labels to apply, at most ${GmailApi.MAX_LABEL_NAMES}")
                                }
                                putJsonObject("remove") {
                                    put("type", "array")
                                    putJsonObject("items") { put("type", "string") }
                                    put("description", "Names of labels to remove, at most ${GmailApi.MAX_LABEL_NAMES}")
                                }
                            },
                        required = listOf("message_id"),
                    ),
            ) { request -> run(MODIFY_LABELS) { modifyLabels(request) } }
        }

    private fun listLabels(): JsonElement =
        JsonArray(
            gmail.listLabels().map {
                buildJsonObject {
                    put("id", it.id)
                    put("name", it.name)
                    put("type", it.type)
                }
            },
        )

    private fun modifyLabels(request: CallToolRequest): JsonElement {
        val change =
            gmail.modifyLabels(
                request.stringArgument("message_id"),
                request.stringListArgument("add"),
                request.stringListArgument("remove"),
            )
        return buildJsonObject {
            put("id", change.messageId)
            putJsonArray("added") { change.added.forEach { add(it) } }
            putJsonArray("removed") { change.removed.forEach { add(it) } }
        }
    }

    private fun search(request: CallToolRequest): JsonElement {
        val query = request.stringArgument("query")
        if (query.isBlank()) throw InvalidArguments("query must not be blank")
        if (query.length > MAX_QUERY_CHARS) throw InvalidArguments("query must be at most $MAX_QUERY_CHARS characters")
        val maxResults = request.maxResultsArgument().coerceIn(1, MAX_RESULTS)
        val hits = gmail.search(query, maxResults)
        return JsonArray(
            hits.map {
                buildJsonObject {
                    put("id", it.id)
                    put("from", it.from)
                    put("subject", it.subject)
                    put("date", it.date)
                    put("snippet", it.snippet)
                }
            },
        )
    }

    private fun get(request: CallToolRequest): JsonElement {
        val message = gmail.get(request.stringArgument("id"))
        return buildJsonObject {
            put("id", message.id)
            put("from", message.from)
            put("to", message.to)
            put("subject", message.subject)
            put("date", message.date)
            put("body", message.body)
            if (message.truncated) put("truncated", true)
        }
    }

    private fun CallToolRequest.stringArgument(name: String): String =
        (arguments?.get(name) as? JsonPrimitive)?.takeIf { it.isString }?.content ?: throw InvalidArguments("$name must be a string")

    private fun CallToolRequest.stringListArgument(name: String): List<String> {
        val value = arguments?.get(name)
        if (value == null || value is JsonNull) return emptyList()
        return (value as? JsonArray)?.map { (it as? JsonPrimitive)?.takeIf { p -> p.isString }?.content ?: throw InvalidArguments("$name must be a list of strings") }
            ?: throw InvalidArguments("$name must be a list of strings")
    }

    private fun CallToolRequest.maxResultsArgument(): Int {
        val value = arguments?.get("max_results") ?: return DEFAULT_RESULTS
        if (value is JsonNull) return DEFAULT_RESULTS
        return (value as? JsonPrimitive)?.intOrNull ?: throw InvalidArguments("max_results must be an integer")
    }

    // Logs the tool name, the outcome and the duration. Never the arguments or the mail (no content in logs).
    private suspend fun run(
        tool: String,
        block: () -> JsonElement,
    ): CallToolResult {
        val started = Instant.now()
        val result =
            try {
                CallToolResult(content = listOf(TextContent(withContext(Dispatchers.IO) { block() }.toString())))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (error: Exception) {
                CallToolResult(content = listOf(TextContent(errorMessage(error))), isError = true)
            }
        System.err.println("tool=$tool ok=${result.isError != true} ms=${Duration.between(started, Instant.now()).toMillis()}")
        return result
    }

    // Only our own fixed messages and the status code are passed on. Anything else, such as a parse error that quotes the
    // response, becomes a fixed phrase.
    private fun errorMessage(error: Exception): String =
        when (error) {
            is InvalidArguments -> error.message!!
            is GmailApiException -> error.message!!
            is IOException -> "could not reach Gmail or the token endpoint"
            else -> "Gmail or the token endpoint sent something this connector could not use"
        }

    companion object {
        const val SEARCH_MESSAGES = "search_messages"
        const val GET_MESSAGE = "get_message"
        const val LIST_LABELS = "list_labels"
        const val MODIFY_LABELS = "modify_labels"
        const val DEFAULT_RESULTS = 10
        const val MAX_RESULTS = 25
        const val MAX_QUERY_CHARS = 500
    }
}
