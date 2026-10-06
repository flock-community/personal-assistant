package community.flock.personalassistant.connector.gmail

import io.modelcontextprotocol.kotlin.sdk.server.Server
import io.modelcontextprotocol.kotlin.sdk.server.ServerOptions
import io.modelcontextprotocol.kotlin.sdk.types.CallToolRequest
import io.modelcontextprotocol.kotlin.sdk.types.CallToolResult
import io.modelcontextprotocol.kotlin.sdk.types.Implementation
import io.modelcontextprotocol.kotlin.sdk.types.ServerCapabilities
import io.modelcontextprotocol.kotlin.sdk.types.TextContent
import io.modelcontextprotocol.kotlin.sdk.types.ToolSchema
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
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
        }

    private fun search(request: CallToolRequest): JsonElement {
        val query = request.stringArgument("query")
        val maxResults = (request.arguments?.get("max_results")?.jsonPrimitive?.int ?: DEFAULT_RESULTS).coerceIn(1, MAX_RESULTS)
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
        }
    }

    private fun CallToolRequest.stringArgument(name: String): String =
        requireNotNull((arguments?.get(name) as? JsonPrimitive)?.content) { "missing argument $name" }

    // Logs the tool name, the outcome and the duration. Never the arguments or the mail (no content in logs).
    private suspend fun run(
        tool: String,
        block: () -> JsonElement,
    ): CallToolResult {
        val started = Instant.now()
        val result =
            runCatching { withContext(Dispatchers.IO) { block() } }
                .fold(
                    onSuccess = { CallToolResult(content = listOf(TextContent(it.toString()))) },
                    onFailure = { CallToolResult(content = listOf(TextContent(errorMessage(it))), isError = true) },
                )
        System.err.println("tool=$tool ok=${result.isError != true} ms=${Duration.between(started, Instant.now()).toMillis()}")
        return result
    }

    // Exception messages here carry a status code or a fixed phrase, never message content.
    private fun errorMessage(error: Throwable): String =
        when (error) {
            is GmailApiException -> error.message!!
            is IllegalArgumentException -> error.message ?: "invalid arguments"
            else -> "the Gmail request failed (${error.javaClass.simpleName})"
        }

    companion object {
        const val SEARCH_MESSAGES = "search_messages"
        const val GET_MESSAGE = "get_message"
        const val DEFAULT_RESULTS = 10
        const val MAX_RESULTS = 25
    }
}
