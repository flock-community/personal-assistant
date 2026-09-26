package community.flock.personalassistant.adapter.outbound.inference

import com.fasterxml.jackson.annotation.JsonInclude
import com.fasterxml.jackson.annotation.JsonProperty
import community.flock.personalassistant.application.port.outbound.UnparseableExtraction
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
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
                    // Field order is generation order under strict schema enforcement (ADR 0005): language must
                    // precede statements so the model commits to the source language before writing them, matching
                    // the order the instruction itself documents.
                    objectOf(
                        "thread" to string,
                        "intent" to string,
                        "title" to string,
                        "language" to string,
                        "statements" to arrayOf(objectOf("message" to integer, "text" to string, "preference" to boolean, "term" to boolean, "backstory" to boolean)),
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

fun replyRequest(model: String?, context: Context, enableThinking: Boolean) = ChatCompletionRequest(model, context.toDtos(), ChatTemplateKwargs(enableThinking))

fun extractionRequest(model: String?, prompt: ExtractionPrompt) =
    ChatCompletionRequest(
        model,
        prompt.conversation.toDtos() + ChatMessage("assistant", prompt.reply) + ChatMessage("user", prompt.instruction),
        // Extraction is a copy task; thinking adds latency to every turn and no accuracy we measured.
        ChatTemplateKwargs(false),
        EXTRACTION_FORMAT,
    )

fun threadSummaryRequest(model: String?, prompt: ThreadSummaryPrompt) =
    ChatCompletionRequest(
        model,
        listOf(ChatMessage("system", prompt.instruction), ChatMessage("user", prompt.facts)),
        ChatTemplateKwargs(false),
    )

fun RestClient.chatCompletion(model: String?, context: Context, enableThinking: Boolean) = chatCompletion(replyRequest(model, context, enableThinking))

fun RestClient.extraction(model: String?, prompt: ExtractionPrompt) = chatCompletion(extractionRequest(model, prompt))

fun RestClient.threadSummary(model: String?, prompt: ThreadSummaryPrompt) = chatCompletion(threadSummaryRequest(model, prompt))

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
