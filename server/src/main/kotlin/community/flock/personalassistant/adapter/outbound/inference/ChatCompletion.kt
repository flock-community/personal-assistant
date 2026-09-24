package community.flock.personalassistant.adapter.outbound.inference

import com.fasterxml.jackson.annotation.JsonInclude
import com.fasterxml.jackson.annotation.JsonProperty
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage
import org.springframework.web.client.RestClient
import org.springframework.web.client.toEntity

data class ChatCompletionRequest(
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val model: String?,
    val messages: List<ChatMessage>,
    @param:JsonProperty("chat_template_kwargs") val chatTemplateKwargs: ChatTemplateKwargs,
)

data class ChatTemplateKwargs(
    @param:JsonProperty("enable_thinking") val enableThinking: Boolean,
)

data class ChatMessage(
    val role: String,
    val content: String,
)

data class ChatCompletionResponse(
    val choices: List<Choice>,
) {
    data class Choice(val message: ChatMessage)
}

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
    post()
        .uri("/v1/chat/completions")
        .body(ChatCompletionRequest(model, context.messages.map { it.toDto() }, ChatTemplateKwargs(enableThinking)))
        .retrieve()
        .toEntity<ChatCompletionResponse>()

fun ChatCompletionResponse?.firstContent(server: String) =
    checkNotNull(this).choices.firstOrNull()?.message?.content ?: error("$server replied without choices")
