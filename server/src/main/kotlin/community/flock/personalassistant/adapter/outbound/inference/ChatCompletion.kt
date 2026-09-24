package community.flock.personalassistant.adapter.outbound.inference

import com.fasterxml.jackson.annotation.JsonInclude
import com.fasterxml.jackson.annotation.JsonProperty
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage

data class ChatCompletionRequest(
    // llama-server serves one model and needs no name.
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
