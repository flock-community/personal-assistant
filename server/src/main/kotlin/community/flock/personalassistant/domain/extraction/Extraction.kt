package community.flock.personalassistant.domain.extraction

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.UserMessage

/** One extraction pass over one Message from the user. */
data class ExtractionPrompt(
    val system: String,
    val user: String,
)

/**
 * The model's answer. [supersedes] holds indexes into the Facts that the prompt listed,
 * because a small model copies a short number more reliably than a UUID.
 */
data class ExtractionReply(
    val thread: String,
    val intent: String,
    val statements: List<String>,
    val supersedes: List<Int>,
)

object ExtractionPrompts {
    fun build(
        message: UserMessage,
        threads: List<Thread>,
        activeThread: Thread?,
        currentFacts: List<Fact>,
    ) = ExtractionPrompt(
        system = SYSTEM,
        user =
            buildString {
                append("Existing threads:\n")
                if (threads.isEmpty()) append("(none)\n")
                threads.forEach { append("- ${it.name}\n") }
                append("\nActive thread: ${activeThread?.name ?: "(none)"}\n")
                append("\nCurrent facts of the active thread:\n")
                if (currentFacts.isEmpty()) append("(none)\n")
                currentFacts.forEachIndexed { index, fact -> append("[$index] ${fact.statement}\n") }
                append("\nMessage:\n${message.text}")
            },
    )

    private val SYSTEM =
        """
        You read one message from the user and return JSON.
        - thread: the strand of the user's life that the message is about, for example "house move". Reuse the name of an existing thread when it fits. Keep the active thread unless the message is clearly about something else. Otherwise give a short new name.
        - intent: one sentence that states what the user wants now in this conversation.
        - statements: each thing the user states about their life, as one sentence that stands alone. Fix grammar and resolve words like "it" and "there". Add nothing that the message does not say. Do not merge two things into one sentence. Keep the language of the message. Leave out questions and small talk. Return an empty list when the message states nothing.
        - supersedes: the numbers of the current facts that the message contradicts or replaces. Return an empty list when there are none.
        """.trimIndent()
}
