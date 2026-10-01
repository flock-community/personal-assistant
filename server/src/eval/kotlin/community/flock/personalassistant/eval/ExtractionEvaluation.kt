package community.flock.personalassistant.eval

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.SessionStateStore
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.application.service.SessionService
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.jdbc.core.simple.JdbcClient
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset

/**
 * A recorded conversation and what the store must hold after it. Each pattern is a case-insensitive regex over Statements.
 * [onboarding]: the Session starts with the Onboarding opening Message, so the reply gets the Onboarding instructions.
 * [current]: each matches a current Fact. [closed]: each matches a superseded Fact. [absent]: none matches any Fact.
 * [apart]: no single Fact matches both patterns of a pair, so two things were not merged. [maxFacts]: at most this many Facts.
 * [preference]: each matches a current Fact stored as a Preference. [notPreference]: each matches a stored Fact, and no
 * Fact it matches is a Preference. [backstory] and [notBackstory]: the same for Backstory.
 * Session state after the last turn (ADR 0012): [constraints] each match a constraint, [noConstraints] match none,
 * [language] matches the language, [decisions] and [openQuestions] each match one of theirs. [lastReply] each match
 * the last reply, for example the naming of a retracted constraint. Every case checks that each constraint occurs
 * word for word in a Message of the user.
 */
data class EvalCase(
    val name: String,
    val turns: List<List<String>>,
    val onboarding: Boolean = false,
    val current: List<String> = emptyList(),
    val closed: List<String> = emptyList(),
    val absent: List<String> = emptyList(),
    val apart: List<List<String>> = emptyList(),
    val maxFacts: Int? = null,
    val preference: List<String> = emptyList(),
    val notPreference: List<String> = emptyList(),
    val backstory: List<String> = emptyList(),
    val notBackstory: List<String> = emptyList(),
    val constraints: List<String> = emptyList(),
    val noConstraints: List<String> = emptyList(),
    val language: String? = null,
    val decisions: List<String> = emptyList(),
    val openQuestions: List<String> = emptyList(),
    val lastReply: List<String> = emptyList(),
)

private data class Check(val name: String, val passed: Boolean)

private data class Run(val facts: List<Fact>, val state: SessionState, val checks: List<Check>)

/**
 * Runs each case of extraction-cases.json against the real model, on an empty store each time, and reports how often
 * each check passed (ADR 0012, ADR 0014). It measures; it does not fail on a low score. Run with `./gradlew eval`.
 *
 * Writes build/reports/eval/extraction.md with every case, and appends one row per full run to
 * src/eval/extraction-results.md (PER-77), so results can be compared over time.
 */
@SpringBootTest
class ExtractionEvaluation : FunSpec() {
    @Autowired
    private lateinit var sessions: SessionRepository

    @Autowired
    private lateinit var facts: FactStore

    @Autowired
    private lateinit var sessionStates: SessionStateStore

    @Autowired
    private lateinit var replyService: ReplyService

    @Autowired
    private lateinit var jdbcClient: JdbcClient

    init {
        extensions(SpringExtension())

        // A full run takes hours of blocking model calls; the default timeout fails a complete run after it returns.
        test("extraction evaluation").config(timeout = kotlin.time.Duration.INFINITE, invocationTimeout = kotlin.time.Duration.INFINITE) {
            val runs = System.getProperty("eval.runs", "5").toInt()
            val only = System.getProperty("eval.case")?.takeIf { it.isNotBlank() }
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<EvalCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("extraction-cases.json")))
                    .filter { only == null || it.name.contains(only, ignoreCase = true) }

            val results = cases.map { case -> case to List(runs) { run(case, replyService) } }
            val report = render(results, runs)
            println(report)
            File("build/reports/eval/extraction.md").apply { parentFile.mkdirs() }.writeText(report)
            // A run of some cases is not comparable with a run of all, so only a full run enters the table.
            if (only == null) appendHistory(results, runs)
        }
    }

    private fun run(case: EvalCase, service: ReplyService): Run {
        clearStore()
        val start = Instant.parse("2026-09-01T08:00:00Z")
        val sessionId = sessions.open(Session(SessionId.mint(), start, null, emptyList()))
        if (case.onboarding) sessions.append(sessionId, listOf(AssistantMessage(MessageId.mint(), start, SessionService.OPENING_MESSAGE, emptyList())))
        case.turns.forEachIndexed { turn, texts ->
            val batch = texts.mapIndexed { index, text -> UserMessage(MessageId.mint(), start.plusSeconds(turn * 600L + index * 10L), text) }
            service.replyNow(sessionId, sessions.append(sessionId, batch))
        }
        val session = checkNotNull(sessions.find(sessionId))
        val stored = facts.findByMessages(session.messages.map { it.id })
        val state = sessionStates.find(sessionId) ?: SessionState.EMPTY
        return Run(stored, state, checks(case, stored) + stateChecks(case, state, session))
    }

    private fun stateChecks(case: EvalCase, state: SessionState, session: Session): List<Check> {
        fun matches(pattern: String, text: String?) = text != null && Regex(pattern, RegexOption.IGNORE_CASE).containsMatchIn(text)
        fun normalized(text: String) = text.lowercase().replace(Regex("\\s+"), " ").trim().trimEnd('.', '!', '?')
        val userTexts = session.messages.filterIsInstance<UserMessage>().map { normalized(it.text) }
        val lastReply = session.messages.filterIsInstance<AssistantMessage>().lastOrNull()?.text
        return case.constraints.map { p -> Check("constraint /$p/", state.constraints.any { matches(p, it) }) } +
            case.noConstraints.map { p -> Check("no constraint /$p/", state.constraints.none { matches(p, it) }) } +
            listOfNotNull(case.language?.let { p -> Check("language /$p/", matches(p, state.language)) }) +
            case.decisions.map { p -> Check("decision /$p/", state.decisions.any { matches(p, it) }) } +
            case.openQuestions.map { p -> Check("open question /$p/", state.openQuestions.any { matches(p, it) }) } +
            case.lastReply.map { p -> Check("last reply /$p/", matches(p, lastReply)) } +
            Check("constraints word for word", state.constraints.all { constraint -> userTexts.any { it.contains(normalized(constraint)) } })
    }

    private fun checks(case: EvalCase, stored: List<Fact>): List<Check> {
        fun matches(pattern: String, fact: Fact) = Regex(pattern, RegexOption.IGNORE_CASE).containsMatchIn(fact.statement)
        val current = stored.filter { it.validTo == null }
        val closed = stored.filter { it.validTo != null }
        return case.current.map { p -> Check("current /$p/", current.any { matches(p, it) }) } +
            case.closed.map { p -> Check("closed /$p/", closed.any { matches(p, it) }) } +
            case.absent.map { p -> Check("absent /$p/", stored.none { matches(p, it) }) } +
            case.apart.map { (a, b) -> Check("apart /$a/ /$b/", stored.none { matches(a, it) && matches(b, it) }) } +
            listOfNotNull(case.maxFacts?.let { Check("at most $it facts", stored.size <= it) }) +
            case.preference.map { p -> Check("preference /$p/", current.any { matches(p, it) && it.part == ModelPart.PREFERENCE }) } +
            case.notPreference.map { p ->
                val matched = stored.filter { matches(p, it) }
                Check("not preference /$p/", matched.isNotEmpty() && matched.none { it.part == ModelPart.PREFERENCE })
            } +
            case.backstory.map { p -> Check("backstory /$p/", current.any { matches(p, it) && it.part == ModelPart.BACKSTORY }) } +
            case.notBackstory.map { p ->
                val matched = stored.filter { matches(p, it) }
                Check("not backstory /$p/", matched.isNotEmpty() && matched.none { it.part == ModelPart.BACKSTORY })
            } +
            Check("first person", stored.none { matches("""\bthe user\b|\bde gebruiker\b""", it) })
    }

    private fun render(results: List<Pair<EvalCase, List<Run>>>, runs: Int) =
        buildString {
            append("# Extraction evaluation\n\n$runs runs per case, each on an empty store.\n")
            for ((case, caseRuns) in results) {
                append("\n## ${case.name}\n\n| Check | Passed |\n|---|---|\n")
                caseRuns.first().checks.indices.forEach { index ->
                    append("| ${caseRuns.first().checks[index].name} | ${caseRuns.count { it.checks[index].passed }}/$runs |\n")
                }
                caseRuns.withIndex().filter { (_, run) -> run.checks.any { !it.passed } }.forEach { (index, run) ->
                    append("\nRun ${index + 1} failed ${run.checks.filter { !it.passed }.joinToString { it.name }}. Facts:\n")
                    run.facts.forEach {
                        append("- ${it.statement}${it.part?.let { part -> " (${part.name.lowercase()})" }.orEmpty()}${if (it.validTo != null) " (closed)" else ""}\n")
                    }
                    append("Session state: ${run.state}\n")
                }
            }
        }

    private fun appendHistory(results: List<Pair<EvalCase, List<Run>>>, runs: Int) {
        val history = File(System.getProperty("eval.history"))
        if (!history.isFile) {
            history.writeText(
                "# Extraction evaluation results\n\n" +
                    "One row per full run of `./gradlew eval`. A cell is checks passed / checks run, over all cases and runs.\n" +
                    "Compare rows with the same cases: when extraction-cases.json changes, the totals change with it.\n" +
                    "Backstory and Not backstory are the checks on the statement's ModelPart.BACKSTORY marking; a Fact wrongly\n" +
                    "marked Backstory costs more than one wrongly left unmarked (PER-77), so Not backstory matters more than\n" +
                    "Backstory. All checks is every check of every case, including the pre-existing regression cases.\n\n" +
                    "This file records both what PER-77 asks for (the merged Backstory prompt, regression plus the new\n" +
                    "Backstory-versus-Preference cases) and what PER-76 asks for (the first Extraction result from a passing\n" +
                    "`eval` task, once PER-87's timeout fix lands): the same run answers both.\n\n" +
                    "| Date | Commit | Runs | Cases | Backstory | Not backstory | All checks |\n" +
                    "|---|---|---|---|---|---|---|\n",
            )
        }
        val date = LocalDate.now(ZoneOffset.UTC)
        val allChecks = results.flatMap { (_, caseRuns) -> caseRuns.flatMap { it.checks } }
        fun score(checks: List<Check>) = if (checks.isEmpty()) "-" else "${checks.count { it.passed }}/${checks.size}"
        val backstoryChecks = allChecks.filter { it.name.startsWith("backstory /") }
        val notBackstoryChecks = allChecks.filter { it.name.startsWith("not backstory /") }
        history.appendText(
            "| $date | ${commit()} | $runs | ${results.size} | ${score(backstoryChecks)} | ${score(notBackstoryChecks)} | ${score(allChecks)} |\n",
        )
        println("Appended to ${history.absolutePath}")
    }

    /** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
    private fun commit(): String {
        fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
        return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/extraction-results.md").isNotEmpty()) "-dirty" else ""
    }

    private fun clearStore() {
        listOf("pending_consolidations", "thread_summary_facts", "thread_summaries", "pending_extractions", "session_states", "messages", "sessions", "facts", "facts_fts", "threads").forEach { jdbcClient.sql("DELETE FROM $it").update() }
    }
}
