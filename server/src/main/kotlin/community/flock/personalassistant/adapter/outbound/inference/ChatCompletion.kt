package community.flock.personalassistant.adapter.outbound.inference

import com.fasterxml.jackson.annotation.JsonInclude
import com.fasterxml.jackson.annotation.JsonProperty
import community.flock.personalassistant.application.port.outbound.UnparseableBackstoryClassification
import community.flock.personalassistant.application.port.outbound.UnparseableExtraction
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.BackstoryClassificationPrompt
import community.flock.personalassistant.domain.extraction.BackstoryClassificationReply
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage
import org.springframework.http.ResponseEntity
import org.springframework.web.client.RestClient
import org.springframework.web.client.toEntity
import tools.jackson.core.JacksonException
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue

data class ChatCompletionRequest(
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val model: String?,
    val messages: List<ChatMessage>,
    @param:JsonProperty("chat_template_kwargs") val chatTemplateKwargs: ChatTemplateKwargs,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) @param:JsonProperty("response_format") val responseFormat: ResponseFormat? = null,
    // PER-109 measurement only: unset on every path except a harness-driven classify() override (BackstoryClassifierEvaluation).
    // Omitted from the body when null, so every other call keeps sending the byte-identical request it sends today.
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val temperature: Double? = null,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) @param:JsonProperty("top_p") val topP: Double? = null,
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val seed: Int? = null,
)

data class ChatTemplateKwargs(
    @param:JsonProperty("enable_thinking") val enableThinking: Boolean,
)

data class ChatMessage(
    val role: String,
    val content: String,
)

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
        @param:JsonProperty("prompt_tokens") val promptTokens: Int?,
        @param:JsonProperty("prompt_tokens_details") val promptTokensDetails: PromptTokensDetails?,
        @param:JsonProperty("total_time") val totalTime: Double?,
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

// PER-106 candidate (a) prototype: one Statement, no conversation to reuse (BackstoryClassificationPrompt's own doc
// says why), so this asks in one system instruction and one user turn rather than continuing a chat.
val BACKSTORY_CLASSIFICATION_FORMAT =
    ResponseFormat(
        type = "json_schema",
        jsonSchema = ResponseFormat.JsonSchema(name = "backstory_classification", strict = true, schema = objectOf("backstory" to boolean)),
    )

private val json = JsonMapper.builder().addModule(kotlinModule()).build()

fun Message.toDto() =
    ChatMessage(
        role =
            when (this) {
                is UserMessage -> "user"
                is AssistantMessage -> "assistant"
            },
        content = text,
    )

private fun Context.toDtos() = listOf(ChatMessage("system", system)) + messages.map { it.toDto() }

fun RestClient.chatCompletion(model: String?, context: Context, enableThinking: Boolean) =
    chatCompletion(ChatCompletionRequest(model, context.toDtos(), ChatTemplateKwargs(enableThinking)))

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

// temperature/topP/seed: PER-109 measurement only (BackstoryClassifierEvaluation), null on the shipped classify path.
fun RestClient.classifyBackstory(
    model: String?,
    prompt: BackstoryClassificationPrompt,
    temperature: Double? = null,
    topP: Double? = null,
    seed: Int? = null,
) = chatCompletion(
    ChatCompletionRequest(
        model,
        listOf(ChatMessage("system", prompt.instruction), ChatMessage("user", prompt.statement)),
        ChatTemplateKwargs(false),
        BACKSTORY_CLASSIFICATION_FORMAT,
        temperature,
        topP,
        seed,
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

fun parseBackstoryClassification(content: String): Boolean =
    try {
        json.readValue<BackstoryClassificationReply>(content).backstory
    } catch (e: JacksonException) {
        throw UnparseableBackstoryClassification(e)
    }
