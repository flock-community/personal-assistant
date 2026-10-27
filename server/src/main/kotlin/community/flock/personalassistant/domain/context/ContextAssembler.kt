package community.flock.personalassistant.domain.context

import community.flock.personalassistant.domain.model.ConnectorExchangeMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter

fun interface TokenCounter {
    fun count(text: String): Int
}

/**
 * Context Assembly budgets in tokens (docs/spec/context-assembly.md). Parts 1 to 4 and 6 have fixed caps; part 5 gets
 * what the window has left. [calendar] caps the calendar block in the first current Message (ADR 0023), 0 when it is off.
 */
data class Budget(
    val window: Int,
    val reply: Int,
    val framing: Int,
    val preferences: Int,
    val backstory: Int,
    val thread: Int,
    val recalled: Int,
    val sessionState: Int,
    val minTurns: Int,
    val dropBlock: Int,
    val part5Floor: Int,
    val chunk: Int,
    /** The most tokens of a Connector result that is stored with the Session (ADR 0021). */
    val connectorResult: Int,
    val calendar: Int = 0,
) {
    init {
        require(part7Limit > 0) { "The context window leaves no room for the current Message" }
        require(chunk <= part7Limit) { "A chunk of $chunk tokens does not fit part 7's limit of $part7Limit" }
    }

    private val fixed get() = reply + framing + preferences + backstory + thread + recalled + sessionState + calendar

    val part7Limit get() = window - fixed - part5Floor

    fun part5(part7: Int) = window - fixed - part7
}

/**
 * Part 3 (ADR 0015): the Thread of the Session's last Extraction and its [lexicon], and the [others] that hold recalled
 * Facts, best match first, each with its Thread summary when Consolidation wrote one. Under the cap the others give way
 * first, then the summary of the current Thread, then the Lexicon.
 */
data class MatchingThreads(
    val current: Thread?,
    val lexicon: List<Fact>,
    val others: List<Thread>,
    val summaries: Map<ThreadId, String> = emptyMap(),
)

/** Part 6. [removedConstraints] are the constraints the user retracted in the batch the last Extraction read; the next reply names each removal. */
data class SessionState(
    val intent: String?,
    val language: String?,
    val constraints: List<String>,
    val decisions: List<String>,
    val openQuestions: List<String>,
    val removedConstraints: List<String> = emptyList(),
) {
    companion object {
        val EMPTY = SessionState(null, null, emptyList(), emptyList(), emptyList())
    }
}

/** [system] is parts 1 and 2. Chat templates accept a system message only before the first turn. */
data class Context(val system: String, val messages: List<Message>)

object ContextAssembler {
    private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)
    private const val PREFERENCES = "The user's preferences, one per line (date · provenance · statement):"
    private const val BACKSTORY = "What the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:"
    private const val RECALLED = "Facts the user stated earlier, one per line (date · provenance · statement):"

    fun assemble(
        framing: String,
        preferences: List<Fact>,
        backstory: List<Fact>,
        threads: MatchingThreads,
        recalled: List<Fact>,
        history: List<Message>,
        sessionState: SessionState?,
        current: List<UserMessage>,
        budget: Budget,
        tokens: TokenCounter,
        time: String?,
        readBack: List<String> = emptyList(),
        calendar: String? = null,
    ): Context {
        require(tokens.count(framing) <= budget.framing) { "System Framing is over its cap of ${budget.framing} tokens" }

        val system =
            listOfNotNull(
                framing,
                section(PREFERENCES, preferences.map(::record), budget.preferences, tokens),
                section(BACKSTORY, backstory.map(::record), budget.backstory, tokens),
            ).joinToString("\n\n")

        val part5 = deriveVerbatimTurns(history, sessionState, current, budget, tokens, readBack)
        val part7 = splitCurrent(current, budget, tokens).second.map {
            if (it.braindump) it.copy(text = SystemFraming.BRAINDUMP_LINE + "\n\n" + it.text) else it
        }
        val matchingThreads = render(threads, budget.thread, tokens)
        val recalledFacts = section(RECALLED, recalled.map(::record), budget.recalled, tokens)
        val state = sessionState?.let { render(it, readBack, budget.sessionState, tokens) }
        // The time line, the calendar block, parts 3 and 4, and part 6 lead the first current Message, after the cached
        // prefix (ADR 0018, ADR 0023, ADR 0012 amendment PER-74).
        val first = part7.first().let { it.copy(text = listOfNotNull(time, calendar, matchingThreads, recalledFacts, state, it.text).joinToString("\n\n")) }

        return Context(system, part5 + first + part7.drop(1))
    }

    /** The [messages] with the Connector exchanges of each reply put in front of it (ADR 0021). */
    fun withConnectorExchanges(messages: List<Message>, exchanges: Map<MessageId, List<ConnectorExchangeMessage>>): List<Message> =
        messages.flatMap { exchanges[it.id].orEmpty() + it }

    /** True when [context] holds the text of a Connector result: ADR 0020 asks again before an Outward Act while it does. */
    fun containsConnectorContent(context: Context): Boolean = context.messages.any { it is ConnectorExchangeMessage && it.exchange.connectorContent }

    /**
     * Part 5: the turns of [history], and the chunks of a long [current] input that part 7 has no room for. Recall searches these before assembly (ADR 0015).
     * Part 6 over its cap takes the excess from part 5, because its constraints and [readBack] Statements are never left out.
     * [readBack] is for Onboarding only: the Statements extracted from the Session's Messages, for the Read-back.
     */
    fun deriveVerbatimTurns(
        history: List<Message>,
        sessionState: SessionState?,
        current: List<UserMessage>,
        budget: Budget,
        tokens: TokenCounter,
        readBack: List<String> = emptyList(),
    ): List<Message> {
        val (earlier, part7) = splitCurrent(current, budget, tokens)
        val part6Excess = sessionState?.let { render(it, readBack, budget.sessionState, tokens) }?.let { tokens.count(it) - budget.sessionState } ?: 0
        return part5(history, earlier, budget.part5(part7.sumOf { tokens.count(it.text) }) - maxOf(0, part6Excess), budget, tokens)
    }

    /**
     * The Facts part 2 renders: the Preferences and the Backstory, each newest first, until the first that does not fit
     * its cap. Recall leaves out only these, so a Fact the cap leaves out can still be recalled (ADR 0019).
     */
    fun shownInPart2(preferences: List<Fact>, backstory: List<Fact>, budget: Budget, tokens: TokenCounter): List<Fact> =
        preferences.take(fitting(PREFERENCES, preferences.map(::record), budget.preferences, tokens)) +
            backstory.take(fitting(BACKSTORY, backstory.map(::record), budget.backstory, tokens))

    /** What each Extraction run reads (ADR 0015): the whole [current] input, or one chunk per run when it is over part 7's limit. */
    fun extractionInputs(current: List<UserMessage>, budget: Budget, tokens: TokenCounter): List<List<UserMessage>> =
        if (isLong(current, budget, tokens)) chunks(current, budget, tokens).map(::listOf) else listOf(current)

    /**
     * How many of [preferences], [backstory] and [recalled] their cap in [budget] leaves out, how many lines the
     * matching Thread block's cap leaves out, and how many of [sessionState]'s decisions and open questions its cap
     * leaves out. Every part is a key of the result, 0 when its cap does not cut. For logging only: a count and a
     * part name, never the Fact or line a cap drops (threat model requirement 1).
     */
    fun capCuts(
        preferences: List<Fact>,
        backstory: List<Fact>,
        threads: MatchingThreads,
        recalled: List<Fact>,
        sessionState: SessionState?,
        readBack: List<String>,
        budget: Budget,
        tokens: TokenCounter,
    ): Map<String, Int> {
        fun lineCount(text: String?) = text?.lines()?.size ?: 0

        val sessionStateDropped =
            sessionState?.let { state ->
                val header = (listOf("Session state:") + sessionStateKept(state, readBack)).joinToString("\n")
                val items = list("Decisions:", state.decisions) + list("Open questions:", state.openQuestions)
                items.size - fitting(header, items, budget.sessionState, tokens)
            } ?: 0

        return mapOf(
            "preferences" to preferences.size - fitting(PREFERENCES, preferences.map(::record), budget.preferences, tokens),
            "backstory" to backstory.size - fitting(BACKSTORY, backstory.map(::record), budget.backstory, tokens),
            // The Thread block shares one cap across several kinds of line (ADR 0015); lines are the unit, not Facts.
            "thread" to lineCount(render(threads, Int.MAX_VALUE, tokens)) - lineCount(render(threads, budget.thread, tokens)),
            "recalled" to recalled.size - fitting(RECALLED, recalled.map(::record), budget.recalled, tokens),
            "sessionState" to sessionStateDropped,
        )
    }

    private fun record(fact: Fact) = "${DAY.format(fact.validFrom)} · ${fact.provenance.name.lowercase()} · ${fact.statement}"

    /** An input over part 7's limit becomes chunks; the last chunks that fit are part 7, the earlier ones go to part 5. */
    private fun splitCurrent(current: List<UserMessage>, budget: Budget, tokens: TokenCounter): Pair<List<UserMessage>, List<UserMessage>> {
        if (!isLong(current, budget, tokens)) return emptyList<UserMessage>() to current

        val chunks = chunks(current, budget, tokens)
        var size = 0
        val part7 = chunks.asReversed().takeWhile { size += tokens.count(it.text); size <= budget.part7Limit }.asReversed()
        return chunks.dropLast(part7.size) to part7
    }

    private fun isLong(current: List<UserMessage>, budget: Budget, tokens: TokenCounter) = current.sumOf { tokens.count(it.text) } > budget.part7Limit

    /** Each chunk keeps the id and time of the Message it comes from. */
    private fun chunks(current: List<UserMessage>, budget: Budget, tokens: TokenCounter) =
        current.flatMap { message -> split(message.text, budget.chunk, tokens).map { message.copy(text = it) } }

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
        // An exchange stays with its reply: the window neither starts on an exchange nor between one and its reply.
        fun splitsExchange(index: Int) = index < candidates.size && (candidates[index] is ConnectorExchangeMessage || (index > 0 && candidates[index - 1] is ConnectorExchangeMessage))
        while (splitsExchange(start)) start++
        // Skipping forward can leave fewer than minTurns: start at the nearest earlier place that keeps them and fits.
        if (candidates.size - start < budget.minTurns) {
            (start - 1 downTo 0).firstOrNull { !splitsExchange(it) && fits(it) && candidates.size - it >= budget.minTurns }?.let { start = it }
        }
        return candidates.drop(start)
    }

    /** The blocks share the cap: their lines are kept in order until the first line that does not fit. A block without lines is left out. */
    private fun render(threads: MatchingThreads, cap: Int, tokens: TokenCounter): String? {
        // A summary is a line of its own under the Thread's name, so a summary over the cap leaves the name.
        fun entry(thread: Thread) = listOf("- ${thread.name}") + listOfNotNull(threads.summaries[thread.id]?.let { "  " + it.replace("\n", "\n  ") })
        val blocks =
            listOfNotNull(
                threads.current?.let { "The thread of this conversation:" to listOf("- ${it.name}") },
                threads.current?.let { "Lexicon of ${it.name}, one term per line (date · provenance · statement):" to threads.lexicon.map(::record) },
                threads.current?.let { "Summary of ${it.name}:" to listOfNotNull(threads.summaries[it.id]) },
                (if (threads.current == null) "Threads that match this conversation:" else "Other threads that match this conversation:") to threads.others.flatMap(::entry),
            )
        var text = ""
        for ((header, lines) in blocks) {
            for ((index, line) in lines.withIndex()) {
                val next =
                    when {
                        index > 0 -> "$text\n$line"
                        text.isEmpty() -> "$header\n$line"
                        else -> "$text\n\n$header\n$line"
                    }
                if (tokens.count(next) > cap) return text.ifEmpty { null }
                text = next
            }
        }
        return text.ifEmpty { null }
    }

    /**
     * Intent, language, constraints and the Read-back Statements are always rendered, also past [cap]: a constraint is
     * never left out, and a Statement left out of the Read-back cannot be corrected.
     * Decisions, then open questions, fill what the cap leaves, in order.
     */
    private fun render(state: SessionState, readBack: List<String>, cap: Int, tokens: TokenCounter): String? {
        val kept = sessionStateKept(state, readBack)
        val header = (listOf("Session state:") + kept).joinToString("\n")
        return section(header, list("Decisions:", state.decisions) + list("Open questions:", state.openQuestions), cap, tokens)
            ?: header.takeIf { kept.isNotEmpty() }
    }

    /** The lines of session state that never cut at the cap: intent, language, constraints and the Read-back Statements. */
    private fun sessionStateKept(state: SessionState, readBack: List<String>): List<String> =
        listOfNotNull(state.intent?.let { "Intent: $it" }, state.language?.let { "Language: $it" }) +
            list("Constraints:", state.constraints) +
            list("Constraints the user took back. Name each one in your reply, so the user can correct it:", state.removedConstraints) +
            list("Statements you recorded in this session:", readBack)

    private fun list(header: String, items: List<String>) = if (items.isEmpty()) emptyList() else listOf(header) + items.map { "- $it" }

    /** The header and the lines that fit under [cap], in order; null when no line fits. */
    private fun section(header: String, lines: List<String>, cap: Int, tokens: TokenCounter): String? {
        val fit = fitting(header, lines, cap, tokens)
        return if (fit == 0) null else (listOf(header) + lines.take(fit)).joinToString("\n")
    }

    /** How many of the [lines], in order, fit under [cap] below the [header]. */
    private fun fitting(header: String, lines: List<String>, cap: Int, tokens: TokenCounter): Int {
        var text = header
        for ((index, line) in lines.withIndex()) {
            text = "$text\n$line"
            if (tokens.count(text) > cap) return index
        }
        return lines.size
    }
}
