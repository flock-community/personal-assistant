package community.flock.personalassistant.domain.extraction

import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.context.SessionState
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
    val language: String = "",
    val constraints: List<ExtractedConstraint> = emptyList(),
    val retracted: List<Int> = emptyList(),
    val decisions: List<String> = emptyList(),
    val openQuestions: List<String> = emptyList(),
    val title: String = "",
)

/**
 * [preference] marks a Statement of how the user wants the assistant to work with them; [backstory] a lasting fact about
 * the user's life that matters in any Thread; [term] one that says what a word means in the Thread.
 */
data class ExtractedStatement(
    val message: Int,
    val text: String,
    // The language of the Message this comes from. Generation order is set by EXTRACTION_FORMAT, where it precedes
    // the text it governs (ADR 0005); the order here is only the order call sites pass it.
    val language: String = "",
    val preference: Boolean = false,
    val term: Boolean = false,
    val backstory: Boolean = false,
)

data class Correction(val fact: Int, val statement: String)

/** A new constraint, copied word for word from the Message its number names. */
data class ExtractedConstraint(val message: Int, val text: String)

/** Which chunk of a long input an Extraction run reads (ADR 0015): [number] counts from 1. */
data class ChunkPosition(val number: Int, val of: Int)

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

/**
 * The session state after this answer. Constraints are never rewritten: a new one is kept only when it [occursIn] its
 * Message, and one leaves only when the answer names it as retracted. The removals
 * of earlier chunks of the same input are [carriedRemovals], so the reply after the input names them all.
 * A blank intent or language keeps the previous one.
 */
fun ExtractionReply.nextSessionState(previous: SessionState, batch: List<UserMessage>, carriedRemovals: List<String> = emptyList()): SessionState {
    val removed = retracted.mapNotNull(previous.constraints::getOrNull).distinct()
    val remaining = previous.constraints - removed.toSet()
    val added =
        constraints.filter { it.occursIn(batch) }.map { it.text.trim() }
            .filter { new -> remaining.none { it.equals(new, ignoreCase = true) } }.distinctBy { it.lowercase() }
    return SessionState(
        intent = intent.trim().ifEmpty { previous.intent },
        language = language.trim().ifEmpty { previous.language },
        constraints = remaining + added,
        decisions = decisions.map { it.trim() }.filter { it.isNotEmpty() },
        openQuestions = openQuestions.map { it.trim() }.filter { it.isNotEmpty() },
        removedConstraints = carriedRemovals + removed,
    )
}

/** The Session's title: the first Extraction that gives one names the Session, and no later one renames it. */
fun ExtractionReply.nextTitle(previous: String?): String? = previous ?: title.trim().ifEmpty { null }

/**
 * Whether the constraint is non-blank and its text occurs in the Message of [batch] its number names. Case, spacing,
 * a final stop and the form of an apostrophe (a model may write ’ where the user typed ') do not count.
 */
fun ExtractedConstraint.occursIn(batch: List<UserMessage>): Boolean {
    val message = batch.getOrNull(this.message) ?: return false
    return text.isNotBlank() && normalized(message.text).contains(normalized(text))
}

private fun normalized(text: String) =
    text.lowercase().replace(Regex("[\u2018\u2019\u02BC]"), "'").replace(Regex("\\s+"), " ").trim().trimEnd('.', '!', '?')

object ExtractionPrompts {
    fun build(
        conversation: Context,
        reply: String,
        batch: List<UserMessage>,
        threads: List<Thread>,
        activeThread: Thread?,
        knownFacts: List<Fact>,
        state: SessionState,
        chunk: ChunkPosition? = null,
    ) = ExtractionPrompt(
        conversation = conversation,
        reply = reply,
        instruction =
            buildString {
                append(INSTRUCTION)
                chunk?.let { append("\n\nThe user sent one long input. Read only this part of it, part ${it.number} of ${it.of}.") }
                append("\n\nMessages:\n")
                batch.forEachIndexed { index, message -> append("[$index] ${message.text}\n") }
                append("\nExisting threads:\n")
                if (threads.isEmpty()) append("(none)\n")
                threads.forEach { append("- ${it.name}\n") }
                append("\nActive thread: ${activeThread?.name ?: "(none)"}\n")
                append("\nKnown facts:\n")
                if (knownFacts.isEmpty()) append("(none)\n")
                knownFacts.forEachIndexed { index, fact -> append("[$index] ${fact.statement}\n") }
                append("\nCurrent constraints:\n")
                if (state.constraints.isEmpty()) append("(none)\n")
                state.constraints.forEachIndexed { index, constraint -> append("[$index] $constraint\n") }
                append("\nCurrent decisions:\n")
                if (state.decisions.isEmpty()) append("(none)\n")
                state.decisions.forEach { append("- $it\n") }
                append("\nCurrent open questions:\n")
                if (state.openQuestions.isEmpty()) append("(none)\n")
                state.openQuestions.forEach { append("- $it\n") }
            }.trimEnd(),
        knownFacts = knownFacts,
    )

    private val INSTRUCTION =
        """
        Stop the conversation here. The user does not see this turn. Read the user's messages listed below and return JSON.
        - thread: the strand of the user's life that the messages are about, for example "house move". Reuse the name of an existing thread when it fits. Keep the active thread unless the messages are clearly about something else. Otherwise give a short new name.
        - intent: one sentence that states what the user wants now in this Session.
        - title: a name for this Session of at most five words, for what the user came to do, in the language of the user's messages, for example "Choosing a new bike".
        - language: the language the user speaks in this Session as a whole, named in English, for example "Dutch". This is the Session's language, not the language of any one message.
        - statements: each thing the user states about their life, as one sentence that stands alone, with message set to the number of the message it comes from. Write in the first person, as the user would say it ("I bike to work"), and name anyone else ("Anouk lives in Lisbon"). One statement says one thing: a message that says two things gives two statements. Fix grammar and resolve words like "it" and "there". Add nothing that the message does not say. Set language to the language of the message the statement comes from, named in English, and write text in that same language; never translate. Messages in one batch may be in different languages, so decide language for each statement on its own message, not on the Session's language. Leave out questions, small talk, and what only your reply said. Leave out what a known fact already states. Leave out a fix to the wording of a known fact; that is a correct. Set preference to true when the statement says how the user wants you to work with them: the language they usually speak, what to call them, what to call you, how hard to push back, how long your replies are. Otherwise set it to false. Set backstory to true when the statement is a lasting fact about the user's own life that matters whatever the conversation is about: their work, where and with whom they live, their family, their health, their history. A fact about someone else in the user's life is not backstory; the user's relation to that person is. A preference is never backstory, and neither is a plan or something that will pass. Otherwise set it to false. Set term to true when the statement says what a word, name or abbreviation means within the thread, such as the jargon of a workplace or a practice. Otherwise set it to false. Return an empty list when the messages state nothing.
        - supersedes: the numbers of the known facts that the messages contradict or replace, because something changed. When a fact you supersede also says something that still holds, add that part as a new statement. Return an empty list when there are none.
        - corrects: the known facts that the user says are wrong about what they said, for example a misheard name. Give the number of the fact and the whole statement rewritten. Change only the wording the user says is wrong. Every other change is a supersede. Return an empty list when there are none.
        - constraints: each new rule or limit the user sets for this Session, such as a budget, a deadline, or something to avoid. Copy the words of the message exactly, with message set to the number of the message. Leave out the current constraints. Return an empty list when there are none.
        - retracted: the numbers of the current constraints that the user takes back. Return an empty list when there are none.
        - decisions: every decision the user has made in this Session: the current decisions that still stand, then the new ones. One sentence each. Leave out a decision the user reversed.
        - openQuestions: every question of this Session that is still open: the current open questions not yet answered, then the new ones. One sentence each.

        Examples, with thread, intent, title, language, constraints, retracted, decisions and openQuestions left out.
        Known facts: (none). Message [0]: "My sister Anouk lives in Lisbon and she has two kids."
        {"statements": [{"message": 0, "language": "English", "text": "Anouk is my sister.", "preference": false, "term": false, "backstory": true}, {"message": 0, "language": "English", "text": "Anouk lives in Lisbon.", "preference": false, "term": false, "backstory": false}, {"message": 0, "language": "English", "text": "Anouk has two kids.", "preference": false, "term": false, "backstory": false}], "supersedes": [], "corrects": []}
        Known facts: [0] I started a new job at Acme and I bike there every day. [1] My manager is Pieter Janssen.
        Message [0]: "Sorry, it's Pieter Jansen, one s. And since Monday I take the train. I also got engaged last week."
        {"statements": [{"message": 0, "language": "English", "text": "Since Monday I take the train to work.", "preference": false, "term": false, "backstory": false}, {"message": 0, "language": "English", "text": "I started a new job at Acme.", "preference": false, "term": false, "backstory": true}, {"message": 0, "language": "English", "text": "I got engaged last week.", "preference": false, "term": false, "backstory": true}], "supersedes": [0], "corrects": [{"fact": 1, "statement": "My manager is Pieter Jansen."}]}
        Known facts: (none). Message [0]: "Just call me Jules. I usually speak Dutch, and push back hard when I'm vague."
        {"statements": [{"message": 0, "language": "English", "text": "I want to be called Jules.", "preference": true, "term": false, "backstory": false}, {"message": 0, "language": "English", "text": "I usually speak Dutch.", "preference": true, "term": false, "backstory": false}, {"message": 0, "language": "English", "text": "I want you to push back hard when I'm vague.", "preference": true, "term": false, "backstory": false}], "supersedes": [], "corrects": []}
        Known facts: (none). Message [0]: "Noem me voortaan maar Jules. Ik spreek meestal Nederlands en duw hard terug als ik vaag ben."
        {"statements": [{"message": 0, "language": "Dutch", "text": "Ik wil voortaan Jules genoemd worden.", "preference": true, "term": false, "backstory": false}, {"message": 0, "language": "Dutch", "text": "Ik spreek meestal Nederlands.", "preference": true, "term": false, "backstory": false}, {"message": 0, "language": "Dutch", "text": "Ik wil dat je hard terugduwt als ik vaag ben.", "preference": true, "term": false, "backstory": false}], "supersedes": [], "corrects": []}
        A Dutch message gets Dutch statements: write in the message's own language even when this instruction and its other examples are in English.
        Known facts: (none). Message [0]: "Ik werk sinds maart bij de gemeente Utrecht." Message [1]: "My manager at work is Fatima Yilmaz." Message [2]: "I'm staying at my brother's place this week while my boiler gets fixed."
        {"statements": [{"message": 0, "language": "Dutch", "text": "Ik werk sinds maart bij de gemeente Utrecht.", "preference": false, "term": false, "backstory": true}, {"message": 1, "language": "English", "text": "My manager at work is Fatima Yilmaz.", "preference": false, "term": false, "backstory": true}, {"message": 2, "language": "English", "text": "I'm staying at my brother's place this week while my boiler gets fixed.", "preference": false, "term": false, "backstory": false}], "supersedes": [], "corrects": []}
        Each statement follows its own message: one batch holds a Dutch statement and an English one, whatever the Session's language is.
        Known facts: (none). Message [0]: "At work a PI is a program increment. Ours ends on Friday."
        {"statements": [{"message": 0, "language": "English", "text": "At work, a PI is a program increment.", "preference": false, "term": true, "backstory": false}, {"message": 0, "language": "English", "text": "Our PI at work ends on Friday.", "preference": false, "term": false, "backstory": false}], "supersedes": [], "corrects": []}
        Known facts: [0] Ik werk bij Rabobenk. [1] Ik fiets elke dag naar Rabobenk.
        Message [0]: "Rabobank, niet Rabobenk."
        {"statements": [], "supersedes": [], "corrects": [{"fact": 0, "statement": "Ik werk bij Rabobank."}, {"fact": 1, "statement": "Ik fiets elke dag naar Rabobank."}]}
        A misheard word is corrected in every known fact that holds it.

        Examples of the session state, with the other fields left out.
        Current constraints: (none). Message [0]: "Help me find a bike. It must cost less than 800 euros, and no e-bikes."
        {"constraints": [{"message": 0, "text": "It must cost less than 800 euros"}, {"message": 0, "text": "no e-bikes"}], "retracted": []}
        Current constraints: [0] It must cost less than 800 euros [1] no e-bikes. Message [0]: "Actually an e-bike is fine."
        {"constraints": [], "retracted": [1]}
        """.trimIndent()
}
