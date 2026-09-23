package community.flock.personalassistant.adapter.outbound.inference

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
