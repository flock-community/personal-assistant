package community.flock.personalassistant.adapter.outbound.inference

import com.fasterxml.jackson.annotation.JsonInclude
import com.fasterxml.jackson.annotation.JsonProperty
import community.flock.personalassistant.application.port.outbound.ModelTurn
import community.flock.personalassistant.application.port.outbound.StreamedReply
import community.flock.personalassistant.application.port.outbound.UnparseableExtraction
import community.flock.personalassistant.domain.connector.ModelTool
import community.flock.personalassistant.domain.connector.ToolCall
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ConnectorExchangeMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.notebook.PagePrompt
import org.springframework.http.HttpHeaders
import org.springframework.http.MediaType
import org.springframework.http.ResponseEntity
import org.springframework.web.client.RestClient
import org.springframework.web.client.toEntity
import tools.jackson.core.JacksonException
import tools.jackson.databind.DeserializationFeature
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue

data class ChatCompletionRequest(
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val model: String?,
    val messages: List<ChatMessage>,
    @param:JsonProperty("chat_template_kwargs") val chatTemplateKwargs: ChatTemplateKwargs,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) @param:JsonProperty("response_format") val responseFormat: ResponseFormat? = null,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val stream: Boolean? = null,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) @param:JsonProperty("stream_options") val streamOptions: StreamOptions? = null,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val tools: List<ToolDefinition>? = null,
)

data class ToolDefinition(val function: ToolFunction, val type: String = "function") {
    data class ToolFunction(val name: String, val description: String, val parameters: Map<String, Any>)
}

// include_usage: the last event carries the token counts the meters show (docs/spec/streaming.md).
data class StreamOptions(
    @param:JsonProperty("include_usage") val includeUsage: Boolean,
)

data class ChatTemplateKwargs(
    @param:JsonProperty("enable_thinking") val enableThinking: Boolean,
)

// An assistant message that asks for a tool has no content, and a tool message answers one call by its id.
data class ChatMessage(
    val role: String,
    val content: String?,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) @param:JsonProperty("tool_calls") val toolCalls: List<ChatToolCall>? = null,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) @param:JsonProperty("tool_call_id") val toolCallId: String? = null,
)

data class ChatToolCall(
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val id: String? = null,
    val function: Function,
    val type: String = "function",
) {
    data class Function(val name: String, val arguments: String)
}

data class ResponseFormat(
    val type: String,
    @param:JsonProperty("json_schema") val jsonSchema: JsonSchema,
) {
    data class JsonSchema(val name: String, val strict: Boolean, val schema: Map<String, Any>)
}

/**
 * [usage] is the OpenAI field; oMLX adds [Usage.totalTime] to it. [timings] is llama-server's own field. Both report how
 * much of the prompt the engine took from its prefix cache.
 */
data class ChatCompletionResponse(
    val choices: List<Choice>,
    val usage: Usage? = null,
    val timings: Timings? = null,
) {
    data class Choice(val message: ChatMessage)

    data class Usage(
        @param:JsonProperty("prompt_tokens") val promptTokens: Int? = null,
        @param:JsonProperty("prompt_tokens_details") val promptTokensDetails: PromptTokensDetails? = null,
        @param:JsonProperty("total_time") val totalTime: Double? = null,
        @param:JsonProperty("completion_tokens") val completionTokens: Int? = null,
    )

    data class PromptTokensDetails(
        @param:JsonProperty("cached_tokens") val cachedTokens: Int?,
    )

    /** [promptN] prompt tokens the engine processed, [cacheN] prompt tokens it reused from the cache. */
    data class Timings(
        @param:JsonProperty("prompt_n") val promptN: Int?,
        @param:JsonProperty("cache_n") val cacheN: Int?,
        @param:JsonProperty("prompt_ms") val promptMs: Double?,
    )
}

/**
 * One server-sent event of a streamed completion. The last events carry [usage] (the usage-only one has no choices)
 * and, from llama-server, [timings]: the same fields as a whole response.
 */
data class ChatCompletionChunk(
    val choices: List<Choice> = emptyList(),
    val usage: ChatCompletionResponse.Usage? = null,
    val timings: ChatCompletionResponse.Timings? = null,
    val error: Any? = null,
) {
    data class Choice(
        val delta: Delta? = null,
        @param:JsonProperty("finish_reason") val finishReason: String? = null,
    )

    data class Delta(
        val content: String? = null,
        @param:JsonProperty("tool_calls") val toolCalls: List<ToolCallDelta>? = null,
    )

    /** A fragment of a call the model writes: the calls of a reply are told apart by [index], and the arguments arrive in pieces. */
    data class ToolCallDelta(val index: Int = 0, val id: String? = null, val function: FunctionDelta? = null)

    data class FunctionDelta(val name: String? = null, val arguments: String? = null)
}

private fun objectOf(vararg properties: Pair<String, Any>) =
    mapOf(
        "type" to "object",
        "properties" to properties.toMap(),
        "required" to properties.map { it.first },
        "additionalProperties" to false,
    )

private fun arrayOf(items: Any) = mapOf("type" to "array", "items" to items)

private val string = mapOf("type" to "string")
private val integer = mapOf("type" to "integer")
private val boolean = mapOf("type" to "boolean")

val EXTRACTION_FORMAT =
    ResponseFormat(
        type = "json_schema",
        jsonSchema =
            ResponseFormat.JsonSchema(
                name = "extraction",
                strict = true,
                schema =
                    // Field order is generation order under strict schema enforcement (ADR 0005): a language must
                    // precede the text it governs. The Session language precedes the statements, and each statement
                    // names the language of its own Message before its text, so one batch can mix languages.
                    objectOf(
                        "thread" to string,
                        "intent" to string,
                        "title" to string,
                        "language" to string,
                        "statements" to
                            arrayOf(
                                objectOf(
                                    "message" to integer,
                                    "language" to string,
                                    "text" to string,
                                    "preference" to boolean,
                                    "term" to boolean,
                                    "backstory" to boolean,
                                ),
                            ),
                        "supersedes" to arrayOf(integer),
                        "corrects" to arrayOf(objectOf("fact" to integer, "statement" to string)),
                        "constraints" to arrayOf(objectOf("message" to integer, "text" to string)),
                        "retracted" to arrayOf(integer),
                        "decisions" to arrayOf(string),
                        "openQuestions" to arrayOf(string),
                    ),
            ),
    )

private val json = JsonMapper.builder().addModule(kotlinModule()).build()

// The server's own responses carry fields this client does not read. Extraction output stays strict: it must match its
// schema or it is unparseable.
private val serverJson = json.rebuild().disable(DeserializationFeature.FAIL_ON_UNKNOWN_PROPERTIES).build()

// A Connector exchange is the call the model made and the tool message that answered it.
fun Message.toDtos() =
    when (this) {
        is UserMessage -> listOf(ChatMessage("user", text))
        is AssistantMessage -> listOf(ChatMessage("assistant", text))
        is ConnectorExchangeMessage -> exchange.toDtos()
    }

private fun Context.toDtos(exchanges: List<ToolExchange> = emptyList()) =
    listOf(ChatMessage("system", system)) + messages.flatMap { it.toDtos() } + exchanges.flatMap { it.toDtos() }

private fun ToolExchange.toDtos() =
    listOf(
        ChatMessage("assistant", null, toolCalls = listOf(ChatToolCall(call.id, ChatToolCall.Function(call.name, call.arguments)))),
        ChatMessage("tool", result, toolCallId = call.id),
    )

private fun ModelTool.toDefinition() = ToolDefinition(ToolDefinition.ToolFunction(name, description, json.readValue<Map<String, Any>>(parametersSchema)))

fun RestClient.chatCompletion(model: String?, context: Context, enableThinking: Boolean) =
    chatCompletion(ChatCompletionRequest(model, context.toDtos(), ChatTemplateKwargs(enableThinking)))

/**
 * A streamed completion: its text, and the counts the last events reported, as a whole response has them. [toolCall] is
 * the call the model asked for instead of a reply, when it did.
 */
data class StreamedCompletion(
    val text: String,
    val usage: ChatCompletionResponse.Usage?,
    val timings: ChatCompletionResponse.Timings?,
    val toolCall: ToolCall? = null,
    val ignoredCalls: Int = 0,
) {
    fun toReply() = StreamedReply(text, usage?.promptTokens, usage?.completionTokens)

    fun toTurn(): ModelTurn = toolCall?.let { ModelTurn.ToolRequest(it, ignoredCalls) } ?: ModelTurn.Reply(toReply())
}

/** The calls of one streamed reply, put together from their fragments. Only the first is kept. */
private class ToolCallFragments {
    private class Partial(var id: String? = null, val name: StringBuilder = StringBuilder(), val arguments: StringBuilder = StringBuilder())

    private val partials = sortedMapOf<Int, Partial>()

    fun add(delta: ChatCompletionChunk.ToolCallDelta) {
        val partial = partials.getOrPut(delta.index) { Partial() }
        delta.id?.let { partial.id = it }
        delta.function?.name?.let(partial.name::append)
        delta.function?.arguments?.let(partial.arguments::append)
    }

    fun ignored(): Int = (partials.values.count { it.name.isNotEmpty() } - 1).coerceAtLeast(0)

    fun first(): ToolCall? =
        partials.entries.firstOrNull { it.value.name.isNotEmpty() }?.let { (index, partial) ->
            ToolCall(partial.id ?: "call_$index", partial.name.toString(), partial.arguments.toString().ifBlank { "{}" })
        }
}

/**
 * The reply as a stream of server-sent events (docs/spec/streaming.md). [onDelta] gets each piece of content in order;
 * [checkHeaders] sees the response headers before the first. A server that ignores `stream` and answers with one JSON
 * body gives one piece.
 */
fun RestClient.streamingChatCompletion(
    model: String?,
    context: Context,
    enableThinking: Boolean,
    server: String,
    onDelta: (String) -> Unit,
    checkHeaders: (HttpHeaders) -> Unit = {},
    tools: List<ModelTool> = emptyList(),
    exchanges: List<ToolExchange> = emptyList(),
): StreamedCompletion =
    checkNotNull(
        post()
            .uri("/v1/chat/completions")
            .body(
                ChatCompletionRequest(
                    model,
                    context.toDtos(exchanges),
                    ChatTemplateKwargs(enableThinking),
                    stream = true,
                    streamOptions = StreamOptions(true),
                    tools = tools.takeIf { it.isNotEmpty() }?.map { it.toDefinition() },
                ),
            )
            .exchange { _, response ->
                // Threat model, logging requirement 1: the status only, a body can carry model output.
                check(response.statusCode.is2xxSuccessful) { "$server replied ${response.statusCode.value()}" }
                checkHeaders(response.headers)
                val body = response.body.bufferedReader(Charsets.UTF_8)
                if (response.headers.contentType?.isCompatibleWith(MediaType.TEXT_EVENT_STREAM) != true) {
                    val whole = serverJson.readValue<ChatCompletionResponse>(body)
                    val calls = whole.choices.firstOrNull()?.message?.toolCalls.orEmpty()
                    if (calls.isNotEmpty()) {
                        val call = calls.first()
                        return@exchange StreamedCompletion("", whole.usage, whole.timings, ToolCall(call.id ?: "call_0", call.function.name, call.function.arguments.ifBlank { "{}" }), calls.size - 1)
                    }
                    return@exchange StreamedCompletion(whole.firstContent(server).also(onDelta), whole.usage, whole.timings)
                }
                val text = StringBuilder()
                val toolCalls = ToolCallFragments()
                var usage: ChatCompletionResponse.Usage? = null
                var timings: ChatCompletionResponse.Timings? = null
                var finished = false
                body.useLines { lines ->
                    for (line in lines) {
                        if (!line.startsWith("data:")) continue
                        val data = line.removePrefix("data:").trim()
                        if (data.isEmpty()) continue
                        if (data == "[DONE]") {
                            finished = true
                            continue
                        }
                        val chunk = serverJson.readValue<ChatCompletionChunk>(data)
                        // Threat model, logging requirement 1: not the error itself, it can quote the prompt.
                        check(chunk.error == null) { "$server sent an error event mid-stream" }
                        chunk.usage?.let { usage = it }
                        chunk.timings?.let { timings = it }
                        val choice = chunk.choices.firstOrNull() ?: continue
                        if (choice.finishReason != null) finished = true
                        choice.delta?.toolCalls?.forEach(toolCalls::add)
                        choice.delta?.content?.takeIf { it.isNotEmpty() }?.let { piece ->
                            text.append(piece)
                            onDelta(piece)
                        }
                    }
                }
                // A stream cut off before its end is a failed reply, not a short one: it is not stored.
                check(finished) { "$server ended the stream before the reply was finished" }
                StreamedCompletion(text.toString(), usage, timings, toolCalls.first(), toolCalls.ignored())
            },
    )

fun RestClient.extraction(model: String?, prompt: ExtractionPrompt) =
    chatCompletion(
        ChatCompletionRequest(
            model,
            prompt.conversation.toDtos() + ChatMessage("assistant", prompt.reply) + ChatMessage("user", prompt.instruction),
            // Extraction is a copy task; thinking adds latency to every turn and no accuracy we measured.
            ChatTemplateKwargs(false),
            EXTRACTION_FORMAT,
        ),
    )

fun RestClient.threadSummary(model: String?, prompt: ThreadSummaryPrompt) =
    chatCompletion(
        ChatCompletionRequest(
            model,
            listOf(ChatMessage("system", prompt.instruction), ChatMessage("user", prompt.facts)),
            ChatTemplateKwargs(false),
        ),
    )

fun RestClient.notebookPage(model: String?, prompt: PagePrompt) =
    chatCompletion(
        ChatCompletionRequest(
            model,
            listOf(ChatMessage("system", prompt.instruction), ChatMessage("user", prompt.input)),
            ChatTemplateKwargs(false),
        ),
    )

private fun RestClient.chatCompletion(request: ChatCompletionRequest): ResponseEntity<ChatCompletionResponse> =
    post()
        .uri("/v1/chat/completions")
        .body(request)
        .retrieve()
        .toEntity<ChatCompletionResponse>()

fun ChatCompletionResponse?.firstContent(server: String) =
    checkNotNull(this).choices.firstOrNull()?.message?.content ?: error("$server replied without choices")

fun parseExtraction(content: String): ExtractionReply =
    try {
        json.readValue(content)
    } catch (e: JacksonException) {
        throw UnparseableExtraction(e)
    }
