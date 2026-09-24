package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage

data class ChatCompletionRequest(
    val model: String,
    val messages: List<ChatMessage>,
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
