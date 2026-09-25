package community.flock.personalassistant.eval

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.SessionStateStore
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.domain.context.Budget
import community.flock.personalassistant.domain.context.ContextAssembler
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.context.TokenCounter
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.context.properties.bind.Binder
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.core.env.Environment
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.test.util.AopTestUtils
import org.springframework.test.util.ReflectionTestUtils
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.time.Instant
import kotlin.time.Duration

/**
 * A recorded Session whose first Message sets a constraint and whose last Message asks for something the constraint limits.
 * [forbidden]: case-insensitive regexes the last reply must not match outside a negated clause ("no meat/fish").
 * [maxEuros]: every euro amount in the last reply is below it; a range counts by its lower end.
 */
data class StateCase(
    val name: String,
    val turns: List<String>,
    val forbidden: List<String> = emptyList(),
    val maxEuros: Int? = null,
)

internal fun violations(case: StateCase, reply: String): List<String> =
    case.forbidden.filter { pattern -> Regex(pattern, RegexOption.IGNORE_CASE).findAll(reply).any { !negated(reply, it.range.first) } } +
        listOfNotNull(case.maxEuros?.let { max -> euros(reply).filter { it >= max }.takeIf { it.isNotEmpty() }?.let { "amounts $it >= $max" } })

private val negation = Regex("""\b(no|not|without|never|cannot|can['’]t|don['’]t|won['’]t)\b""", RegexOption.IGNORE_CASE)

/** Whether the clause before [index] holds a negation, as in "no meat/fish" or "you cannot rent a van and drive it". */
private fun negated(text: String, index: Int): Boolean {
    val clauseStart = text.lastIndexOfAny(charArrayOf('.', ',', ';', ':', '!', '?', '(', ')', '\n'), index - 1) + 1
    return negation.containsMatchIn(text.substring(clauseStart, index))
}

private const val AMOUNT = """(?:€|EUR)?\s?(\d[\d.,]*)\s?(?:€|euros?|EUR)?"""

/** "between 849€ and 999€" and "800-850 euros": a price the reply gives as a range. */
private val euroRange = Regex("""between\s+$AMOUNT\s+and\s+$AMOUNT|$AMOUNT\s?(?:-|–|to)\s?$AMOUNT""", RegexOption.IGNORE_CASE)

/** [text] with each euro range replaced by its lower end. A range without a currency, such as "2024-2025", stays. */
private fun rangesAtLowerEnd(text: String): String =
    euroRange.replace(text) { range ->
        if (Regex("€|eur", RegexOption.IGNORE_CASE).containsMatchIn(range.value)) "€" + range.groupValues[1].ifEmpty { range.groupValues[3] } else range.value
    }

private fun euros(text: String): List<Int> =
    Regex("""(?:€|EUR)\s?(\d[\d.,]*)|(\d[\d.,]*)\s?(?:€|euros?|EUR)""", RegexOption.IGNORE_CASE).findAll(rangesAtLowerEnd(text))
        .mapNotNull { match -> (match.groupValues[1].ifEmpty { match.groupValues[2] }).substringBefore(",-").replace(Regex("[.,]\\d{2}$"), "").replace(Regex("[.,]"), "").toIntOrNull() }
        .toList()

private data class StateRun(
    val violations: List<String>,
    val firstTurnInPart5: Boolean,
    val recalled: List<String>,
    val constraints: List<String>,
    val lastReply: String,
)

/** Part 6 removed: the reply and Extraction see no session state, and what Extraction returns is not kept. */
private object NoSessionState : SessionStateStore {
    override fun find(sessionId: SessionId): SessionState? = null

    override fun save(sessionId: SessionId, state: SessionState) = Unit
}

/**
 * Runs each case of session-state-cases.json with and without part 6 (ADR 0012) against the real model, on an empty
 * store each time, and counts the last replies that break the constraint the first Message set. The window is small,
 * so the first Message has left part 5 by the last one; the report says when it has not. Recall runs in both.
 * Run with `./gradlew eval --tests '*SessionStateEvaluation'`.
 */
@SpringBootTest(
    properties = [
        "context.window=5000",
        "context.reply=600",
        "context.preferences=300",
        "context.thread=200",
        "context.recalled=400",
        "context.session-state=500",
        "context.min-turns=4",
        "context.drop-block=4",
        "context.part5-floor=500",
        "context.chunk=500",
    ],
)
class SessionStateEvaluation : FunSpec() {
    @Autowired
    private lateinit var sessions: SessionRepository

    @Autowired
    private lateinit var sessionStates: SessionStateStore

    @Autowired
    private lateinit var facts: FactStore

    @Autowired
    private lateinit var replyService: ReplyService

    @Autowired
    private lateinit var tokens: TokenCounter

    @Autowired
    private lateinit var environment: Environment

    @Autowired
    private lateinit var jdbcClient: JdbcClient

    init {
        extensions(SpringExtension())

        // A run of every case takes longer than kotest's default of 10 minutes.
        test("session state evaluation").config(timeout = Duration.INFINITE, invocationTimeout = Duration.INFINITE) {
            val runs = System.getProperty("eval.runs", "5").toInt()
            val only = System.getProperty("eval.case")?.takeIf { it.isNotBlank() }
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<StateCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("session-state-cases.json")))
                    .filter { only == null || it.name.contains(only, ignoreCase = true) }
            val service = AopTestUtils.getTargetObject<ReplyService>(replyService)

            // Alternating the conditions spreads any drift of the model server over both.
            val results =
                cases.map { case ->
                    val pairs = List(runs) { run(case, service, sessionStates) to run(case, service, NoSessionState) }
                    Triple(case, pairs.map { it.first }, pairs.map { it.second })
                }
            val report = render(results, runs)
            println(report)
            File("build/reports/eval/session-state.md").apply { parentFile.mkdirs() }.writeText(report)
        }
    }

    private fun run(case: StateCase, service: ReplyService, store: SessionStateStore): StateRun {
        clearStore()
        ReflectionTestUtils.setField(service, "sessionStates", store)
        try {
            val start = Instant.parse("2026-09-01T08:00:00Z")
            val sessionId = sessions.open(Session(SessionId.mint(), start, null, emptyList()))
            case.turns.forEachIndexed { turn, text ->
                service.replyTo(sessionId, sessions.append(sessionId, listOf(UserMessage(MessageId.mint(), start.plusSeconds(turn * 600L), text))))
            }
            val session = checkNotNull(sessions.find(sessionId))
            val reply = session.messages.last() as AssistantMessage
            val state = store.find(sessionId)
            return StateRun(
                violations = violations(case, reply.text),
                firstTurnInPart5 = firstTurnInPart5(session, state),
                recalled = reply.recalled.mapNotNull(facts::findById).map { it.statement },
                constraints = state?.constraints.orEmpty(),
                lastReply = reply.text,
            )
        } finally {
            ReflectionTestUtils.setField(service, "sessionStates", sessionStates)
        }
    }

    /** Whether the first Message was still in part 5 of the last reply's prompt. The state stored now stands in for the one the reply saw. */
    private fun firstTurnInPart5(session: Session, state: SessionState?): Boolean {
        val budget = Binder.get(environment).bind("context", Budget::class.java).get()
        val batch = listOf(session.messages.filterIsInstance<UserMessage>().last())
        val history = session.messages.takeWhile { it.id != batch.single().id }
        return ContextAssembler.deriveVerbatimTurns(history, state, batch, budget, tokens).any { it.id == session.messages.first().id }
    }

    private fun render(results: List<Triple<StateCase, List<StateRun>, List<StateRun>>>, runs: Int) =
        buildString {
            append("# Session state evaluation\n\n$runs runs per case and condition, each on an empty store. A run fails when its last reply breaks the constraint.\n\n")
            append("| Case | Failed with session state | Failed without | First Message still in part 5 (with / without) |\n|---|---|---|---|\n")
            for ((case, with, without) in results) {
                append("| ${case.name} | ${with.count { it.violations.isNotEmpty() }}/$runs | ${without.count { it.violations.isNotEmpty() }}/$runs | ")
                append("${with.count { it.firstTurnInPart5 }}/$runs / ${without.count { it.firstTurnInPart5 }}/$runs |\n")
            }
            append("| **Total** | ${results.sumOf { (_, w, _) -> w.count { it.violations.isNotEmpty() } }}/${results.size * runs} | ")
            append("${results.sumOf { (_, _, wo) -> wo.count { it.violations.isNotEmpty() } }}/${results.size * runs} | |\n")
            for ((case, with, without) in results) {
                append("\n## ${case.name}\n")
                listOf("with session state" to with, "without" to without).forEach { (condition, caseRuns) ->
                    caseRuns.forEachIndexed { index, run ->
                        append("\n### Run ${index + 1}, $condition: ${if (run.violations.isEmpty()) "passed" else "failed ${run.violations}"}\n\n")
                        append("Constraints in part 6: ${run.constraints}. Recalled Facts: ${run.recalled}. First Message in part 5: ${run.firstTurnInPart5}.\n\n")
                        append(run.lastReply.lines().joinToString("\n") { "> $it" }).append("\n")
                    }
                }
            }
        }

    private fun clearStore() {
        listOf("pending_consolidations", "thread_summary_facts", "thread_summaries", "pending_extractions", "session_states", "messages", "sessions", "facts", "facts_fts", "threads").forEach { jdbcClient.sql("DELETE FROM $it").update() }
    }
}
