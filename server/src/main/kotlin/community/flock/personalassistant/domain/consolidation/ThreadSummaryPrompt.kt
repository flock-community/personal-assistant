package community.flock.personalassistant.domain.consolidation

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Thread
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

/** One model call that writes a Thread summary: [instruction] as the system message, [facts] as the user message. */
data class ThreadSummaryPrompt(val instruction: String, val facts: String)

object ThreadSummaryPrompts {
    private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)

    fun build(thread: Thread, facts: List<Fact>) =
        ThreadSummaryPrompt(
            instruction = INSTRUCTION,
            facts =
                buildString {
                    append("Thread: ${thread.name}\n\nFacts, one per line (date · provenance · statement):\n")
                    facts.forEach { append("${DAY.format(it.validFrom)} · ${it.provenance.name.lowercase()} · ${it.statement}\n") }
                }.trimEnd(),
        )

    const val INSTRUCTION_START = "Write the summary of one thread"

    private val INSTRUCTION =
        """
        $INSTRUCTION_START: a strand of the user's life that you track. You read it later, beside the user's next messages, to recall where the thread stands.
        - Use only what the facts below say. Add nothing, and leave nothing out that changes where the thread stands.
        - A statement in the first person is the user speaking; write "the user" for it. Name anyone else as the facts name them.
        - A fact marked inferred is something you worked out, not something the user said. Keep it marked as your inference.
        - Keep dates that matter. Write in the language of the facts. Never translate a term.
        - Plain prose, no heading, no list, at most 120 words.
        """.trimIndent()
}
