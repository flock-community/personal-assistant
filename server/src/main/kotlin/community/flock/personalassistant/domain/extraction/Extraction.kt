package community.flock.personalassistant.domain.extraction

import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.UserMessage

/**
 * The Extraction turn (ADR 0015): the reply's [conversation], the [reply], then [instruction] as the next user turn.
 * Reusing the reply's conversation lets the engine reuse the processed prompt. The instruction numbers [knownFacts] in order.
 */
data class ExtractionPrompt(
    val conversation: Context,
    val reply: String,
    val instruction: String,
    val knownFacts: List<Fact>,
)

/**
 * The model's answer. Numbers index the Messages and the known Facts that the instruction listed,
 * because a small model copies a short number more reliably than a UUID.
 */
data class ExtractionReply(
    val thread: String,
    val intent: String,
    val statements: List<ExtractedStatement>,
    val supersedes: List<Int>,
    val corrects: List<Correction>,
)

/** [preference] marks a Statement of how the user wants the assistant to work with them; [term] one that says what a word means in the Thread. */
data class ExtractedStatement(val message: Int, val text: String, val preference: Boolean = false, val term: Boolean = false)

data class Correction(val fact: Int, val statement: String)

/** The writes an Extraction answer asks for, with every number resolved to a Message of the batch or a known Fact. */
data class ExtractionPlan(
    val save: List<Pair<UserMessage, ExtractedStatement>>,
    val supersede: List<Fact>,
    val correct: List<Pair<Fact, String>>,
)

/**
 * Drops numbers that name nothing and blank text. A Fact both corrected and superseded is only corrected:
 * the model gave its right wording and no successor, and applying both would leave no current Fact.
 */
fun ExtractionReply.plan(batch: List<UserMessage>, knownFacts: List<Fact>): ExtractionPlan {
    val correct =
        corrects.filter { it.statement.isNotBlank() }
            .mapNotNull { correction -> knownFacts.getOrNull(correction.fact)?.let { it to correction.statement.trim() } }
            .distinctBy { it.first.id }
    val corrected = correct.map { it.first.id }.toSet()
    return ExtractionPlan(
        save = statements.filter { it.text.isNotBlank() }.mapNotNull { statement -> batch.getOrNull(statement.message)?.let { it to statement.copy(text = statement.text.trim()) } },
        supersede = supersedes.mapNotNull(knownFacts::getOrNull).distinctBy { it.id }.filter { it.id !in corrected },
        correct = correct,
    )
}

object ExtractionPrompts {
    fun build(
        conversation: Context,
        reply: String,
        batch: List<UserMessage>,
        threads: List<Thread>,
        activeThread: Thread?,
        knownFacts: List<Fact>,
    ) = ExtractionPrompt(
        conversation = conversation,
        reply = reply,
        instruction =
            buildString {
                append(INSTRUCTION)
                append("\n\nMessages:\n")
                batch.forEachIndexed { index, message -> append("[$index] ${message.text}\n") }
                append("\nExisting threads:\n")
                if (threads.isEmpty()) append("(none)\n")
                threads.forEach { append("- ${it.name}\n") }
                append("\nActive thread: ${activeThread?.name ?: "(none)"}\n")
                append("\nKnown facts:\n")
                if (knownFacts.isEmpty()) append("(none)\n")
                knownFacts.forEachIndexed { index, fact -> append("[$index] ${fact.statement}\n") }
            }.trimEnd(),
        knownFacts = knownFacts,
    )

    private val INSTRUCTION =
        """
        Stop the conversation here. The user does not see this turn. Read the user's messages listed below and return JSON.
        - thread: the strand of the user's life that the messages are about, for example "house move". Reuse the name of an existing thread when it fits. Keep the active thread unless the messages are clearly about something else. Otherwise give a short new name.
        - intent: one sentence that states what the user wants now in this Session.
        - statements: each thing the user states about their life, as one sentence that stands alone, with message set to the number of the message it comes from. Write in the first person, as the user would say it ("I bike to work"), and name anyone else ("Anouk lives in Lisbon"). One statement says one thing: a message that says two things gives two statements. Fix grammar and resolve words like "it" and "there". Add nothing that the message does not say. Write each statement in the language of its message; never translate. Leave out questions, small talk, and what only your reply said. Leave out what a known fact already states. Leave out a fix to the wording of a known fact; that is a correct. Set preference to true when the statement says how the user wants you to work with them: the language they usually speak, what to call them, what to call you, how hard to push back, how long your replies are. Otherwise set it to false. Set term to true when the statement says what a word, name or abbreviation means within the thread, such as the jargon of a workplace or a practice. Otherwise set it to false. Return an empty list when the messages state nothing.
        - supersedes: the numbers of the known facts that the messages contradict or replace, because something changed. When a fact you supersede also says something that still holds, add that part as a new statement. Return an empty list when there are none.
        - corrects: the known facts that the user says are wrong about what they said, for example a misheard name. Give the number of the fact and the whole statement rewritten. Change only the wording the user says is wrong. Every other change is a supersede. Return an empty list when there are none.

        Examples, with thread and intent left out.
        Known facts: (none). Message [0]: "My sister Anouk lives in Lisbon and she has two kids."
        {"statements": [{"message": 0, "text": "Anouk is my sister.", "preference": false, "term": false}, {"message": 0, "text": "Anouk lives in Lisbon.", "preference": false, "term": false}, {"message": 0, "text": "Anouk has two kids.", "preference": false, "term": false}], "supersedes": [], "corrects": []}
        Known facts: [0] I started a new job at Acme and I bike there every day. [1] My manager is Pieter Janssen.
        Message [0]: "Sorry, it's Pieter Jansen, one s. And since Monday I take the train."
        {"statements": [{"message": 0, "text": "Since Monday I take the train to work.", "preference": false, "term": false}, {"message": 0, "text": "I started a new job at Acme.", "preference": false, "term": false}], "supersedes": [0], "corrects": [{"fact": 1, "statement": "My manager is Pieter Jansen."}]}
        Known facts: (none). Message [0]: "Just call me Jules. I usually speak Dutch, and push back hard when I'm vague."
        {"statements": [{"message": 0, "text": "I want to be called Jules.", "preference": true, "term": false}, {"message": 0, "text": "I usually speak Dutch.", "preference": true, "term": false}, {"message": 0, "text": "I want you to push back hard when I'm vague.", "preference": true, "term": false}], "supersedes": [], "corrects": []}
        Known facts: (none). Message [0]: "At work a PI is a program increment. Ours ends on Friday."
        {"statements": [{"message": 0, "text": "At work, a PI is a program increment.", "preference": false, "term": true}, {"message": 0, "text": "Our PI at work ends on Friday.", "preference": false, "term": false}], "supersedes": [], "corrects": []}
        Known facts: [0] Ik werk bij Rabobenk. [1] Ik fiets elke dag naar Rabobenk.
        Message [0]: "Rabobank, niet Rabobenk."
        {"statements": [], "supersedes": [], "corrects": [{"fact": 0, "statement": "Ik werk bij Rabobank."}, {"fact": 1, "statement": "Ik fiets elke dag naar Rabobank."}]}
        A misheard word is corrected in every known fact that holds it.
        """.trimIndent()
}
