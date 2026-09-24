package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

fun interface TokenCounter {
    fun count(text: String): Int
}

/** ADR 0012 budgets in tokens. Parts 1 to 4 and 6 have fixed caps; part 5 gets what the window has left. */
data class Budget(
    val window: Int,
    val reply: Int,
    val framing: Int,
    val preferences: Int,
    val thread: Int,
    val recalled: Int,
    val sessionState: Int,
    val minTurns: Int,
    val dropBlock: Int,
    val part5Floor: Int,
    val chunk: Int,
) {
    init {
        require(part7Limit > 0) { "The context window leaves no room for the current Message" }
        require(chunk <= part7Limit) { "A chunk of $chunk tokens does not fit part 7's limit of $part7Limit" }
    }

    private val fixed get() = reply + framing + preferences + thread + recalled + sessionState

    val part7Limit get() = window - fixed - part5Floor

    fun part5(part7: Int) = window - fixed - part7
}

data class ActiveThread(val name: String, val lexicon: List<Fact>)

data class SessionState(
    val intent: String?,
    val language: String?,
    val constraints: List<String>,
    val decisions: List<String>,
    val openQuestions: List<String>,
)

/** [system] is parts 1 to 4. Chat templates accept a system message only before the first turn. */
data class Context(val system: String, val messages: List<Message>)

object ContextAssembler {
    private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)

    fun assemble(
        framing: String,
        preferences: List<Fact>,
        thread: ActiveThread?,
        recalled: List<Fact>,
        history: List<Message>,
        sessionState: SessionState?,
        current: List<UserMessage>,
        budget: Budget,
        tokens: TokenCounter,
    ): Context {
        require(tokens.count(framing) <= budget.framing) { "System Framing is over its cap of ${budget.framing} tokens" }

        // Parts 2, 3, 4 and 6 render placeholders until PER-47, PER-48, PER-49 and PER-50 settle them.
        val system =
            listOfNotNull(
                framing,
                section("Preferences:", preferences.map(::record), budget.preferences, tokens),
                thread?.let { section("Active thread: ${it.name}", it.lexicon.map(::record), budget.thread, tokens) ?: "Active thread: ${it.name}" },
                section("Facts the user stated earlier, one per line (date · provenance · statement):", recalled.map(::record), budget.recalled, tokens),
            ).joinToString("\n\n")

        val (earlier, part7) = splitCurrent(current, budget, tokens)
        val part5 = part5(history, earlier, budget.part5(part7.sumOf { tokens.count(it.text) }), budget, tokens)
        val state = sessionState?.let { render(it, budget.sessionState, tokens) }
        val first = part7.first().let { if (state == null) it else it.copy(text = "$state\n\n${it.text}") }

        return Context(system, part5 + first + part7.drop(1))
    }

    /** Part 1 until PER-41 loads the System Framing from resources. */
    fun framing(today: Instant) = "$FRAMING\n\nToday is ${DAY.format(today)}."

    private val FRAMING =
        """
        You are a sparring partner. Question the user, push back, and help them reach their own conclusion.
        Facts the user stated earlier are what the user said then. They can be out of date. Use them where they help.
        When you use one, name it once with its date, so the user can correct it.
        """.trimIndent()

    private fun record(fact: Fact) = "${DAY.format(fact.validFrom)} · ${fact.provenance.name.lowercase()} · ${fact.statement}"

    /** An input over part 7's limit becomes chunks; the last chunks that fit are part 7, the earlier ones go to part 5. */
    private fun splitCurrent(current: List<UserMessage>, budget: Budget, tokens: TokenCounter): Pair<List<UserMessage>, List<UserMessage>> {
        if (current.sumOf { tokens.count(it.text) } <= budget.part7Limit) return emptyList<UserMessage>() to current

        val chunks = current.flatMap { message -> split(message.text, budget.chunk, tokens).map { message.copy(text = it) } }
        var size = 0
        val part7 = chunks.asReversed().takeWhile { size += tokens.count(it.text); size <= budget.part7Limit }.asReversed()
        return chunks.dropLast(part7.size) to part7
    }

    /** Beside a long input, the turns before it keep the part 5 floor; the earlier chunks that fit the rest follow them. */
    private fun part5(history: List<Message>, earlier: List<UserMessage>, limit: Int, budget: Budget, tokens: TokenCounter): List<Message> {
        if (earlier.isEmpty()) return turnWindow(history, limit, budget, tokens)

        val turns = turnWindow(history, minOf(budget.part5Floor, limit), budget, tokens)
        var room = limit - turns.sumOf { tokens.count(it.text) }
        return turns + earlier.asReversed().takeWhile { room -= tokens.count(it.text); room >= 0 }.asReversed()
    }

    /** Part 5 starts at a multiple of dropBlock, so its start, and the cached prefix, moves only in blocks. */
    private fun turnWindow(candidates: List<Message>, limit: Int, budget: Budget, tokens: TokenCounter): List<Message> {
        val sizes = candidates.map { tokens.count(it.text) }
        fun fits(start: Int) = sizes.drop(start).sum() <= limit

        var start = (0..candidates.size step budget.dropBlock).firstOrNull(::fits) ?: candidates.size
        while (candidates.size - start < budget.minTurns && start > 0 && fits(start - 1)) start--
        return candidates.drop(start)
    }

    private fun render(state: SessionState, cap: Int, tokens: TokenCounter): String? {
        fun list(header: String, items: List<String>) = if (items.isEmpty()) emptyList() else listOf(header) + items.map { "- $it" }

        val lines =
            listOfNotNull(state.intent?.let { "Intent: $it" }, state.language?.let { "Language: $it" }) +
                list("Constraints:", state.constraints) +
                list("Decisions:", state.decisions) +
                list("Open questions:", state.openQuestions)
        return section("Session state:", lines, cap, tokens)
    }

    /** The header and the lines that fit under [cap], in order; null when no line fits. */
    private fun section(header: String, lines: List<String>, cap: Int, tokens: TokenCounter): String? {
        var text = header
        for (line in lines) {
            val next = "$text\n$line"
            if (tokens.count(next) > cap) break
            text = next
        }
        return text.takeIf { it != header }
    }
}
