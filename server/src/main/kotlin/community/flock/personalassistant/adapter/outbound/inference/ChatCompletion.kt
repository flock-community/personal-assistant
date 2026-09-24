package community.flock.personalassistant.adapter.outbound.inference

import com.fasterxml.jackson.annotation.JsonInclude
import com.fasterxml.jackson.annotation.JsonProperty
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage
import org.springframework.http.ResponseEntity
import org.springframework.web.client.RestClient
import org.springframework.web.client.toEntity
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

data class ChatCompletionResponse(
    val choices: List<Choice>,
) {
    data class Choice(val message: ChatMessage)
}

private val stringList = mapOf("type" to "array", "items" to mapOf("type" to "string"))

val EXTRACTION_FORMAT =
    ResponseFormat(
        type = "json_schema",
        jsonSchema =
            ResponseFormat.JsonSchema(
                name = "extraction",
                strict = true,
                schema =
                    mapOf(
                        "type" to "object",
                        "properties" to
                            mapOf(
                                "thread" to mapOf("type" to "string"),
                                "intent" to mapOf("type" to "string"),
                                "statements" to stringList,
                                "supersedes" to mapOf("type" to "array", "items" to mapOf("type" to "integer")),
                            ),
                        "required" to listOf("thread", "intent", "statements", "supersedes"),
                        "additionalProperties" to false,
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

fun RestClient.chatCompletion(model: String?, context: Context, enableThinking: Boolean) =
    chatCompletion(ChatCompletionRequest(model, listOf(ChatMessage("system", context.system)) + context.messages.map { it.toDto() }, ChatTemplateKwargs(enableThinking)))

fun RestClient.extraction(model: String?, prompt: ExtractionPrompt) =
    chatCompletion(
        ChatCompletionRequest(
            model,
            listOf(ChatMessage("system", prompt.system), ChatMessage("user", prompt.user)),
            // Extraction is a copy task; thinking adds latency to every turn and no accuracy we measured.
            ChatTemplateKwargs(false),
            EXTRACTION_FORMAT,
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

fun parseExtraction(content: String): ExtractionReply = json.readValue(content)
