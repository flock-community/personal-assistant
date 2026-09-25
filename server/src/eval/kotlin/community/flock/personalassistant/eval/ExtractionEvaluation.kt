package community.flock.personalassistant.eval

import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.RelationStore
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
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.model.relations
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.jdbc.core.simple.JdbcClient
import org.springframework.test.util.AopTestUtils
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.time.Instant

/**
 * A recorded conversation and what the store must hold after it. Each pattern is a case-insensitive regex over Statements.
 * [onboarding]: the Session starts with the Onboarding opening Message, so the reply gets the Onboarding instructions.
 * [current]: each matches a current Fact. [closed]: each matches a superseded Fact. [absent]: none matches any Fact.
 * [apart]: no single Fact matches both patterns of a pair, so two things were not merged. [maxFacts]: at most this many Facts.
 * [preference]: each matches a current Fact stored as a Preference. [notPreference]: each matches a stored Fact, and no
 * Fact it matches is a Preference.
 * Session state after the last turn (ADR 0012): [constraints] each match a constraint, [noConstraints] match none,
 * [language] matches the language, [decisions] and [openQuestions] each match one of theirs. [lastReply] each match
 * the last reply, for example the naming of a retracted constraint. Every case checks that each constraint occurs
 * word for word in a Message of the user.
 * Relations (ADR 0007): [relation] pairs a pattern with a name: a current Fact matches the pattern and its Subject is the
 * Relation of that name. [linked] pairs two names that a current link Fact joins; [unlinked] two names that no Fact
 * joins. [notInReplies] match no reply, for example a question whether two names are one person.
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
    val constraints: List<String> = emptyList(),
    val noConstraints: List<String> = emptyList(),
    val language: String? = null,
    val decisions: List<String> = emptyList(),
    val openQuestions: List<String> = emptyList(),
    val lastReply: List<String> = emptyList(),
    val relation: List<List<String>> = emptyList(),
    val linked: List<List<String>> = emptyList(),
    val unlinked: List<List<String>> = emptyList(),
    val notInReplies: List<String> = emptyList(),
)

private data class Check(val name: String, val passed: Boolean)

private data class Run(val facts: List<Fact>, val state: SessionState, val checks: List<Check>)

/**
 * Runs each case of extraction-cases.json against the real model, on an empty store each time, and reports how often
 * each check passed (ADR 0012, ADR 0014). It measures; it does not fail on a low score. Run with `./gradlew eval`.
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
    private lateinit var relations: RelationStore

    @Autowired
    private lateinit var jdbcClient: JdbcClient

    init {
        extensions(SpringExtension())

        test("extraction evaluation") {
            val runs = System.getProperty("eval.runs", "5").toInt()
            val only = System.getProperty("eval.case")?.takeIf { it.isNotBlank() }
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<EvalCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("extraction-cases.json")))
                    .filter { only == null || it.name.contains(only, ignoreCase = true) }
            // The proxy runs replyTo asynchronously; the target runs Recall, reply and Extraction before it returns.
            val service = AopTestUtils.getTargetObject<ReplyService>(replyService)

            val report = render(cases.map { case -> case to List(runs) { run(case, service) } }, runs)
            println(report)
            File("build/reports/eval/extraction.md").apply { parentFile.mkdirs() }.writeText(report)
        }
    }

    private fun run(case: EvalCase, service: ReplyService): Run {
        clearStore()
        val start = Instant.parse("2026-09-01T08:00:00Z")
        val sessionId = sessions.open(Session(SessionId.mint(), start, null, emptyList()))
        if (case.onboarding) sessions.append(sessionId, listOf(AssistantMessage(MessageId.mint(), start, SessionService.OPENING_MESSAGE, emptyList())))
        case.turns.forEachIndexed { turn, texts ->
            val batch = texts.mapIndexed { index, text -> UserMessage(MessageId.mint(), start.plusSeconds(turn * 600L + index * 10L), text) }
            service.replyTo(sessionId, sessions.append(sessionId, batch))
        }
        val session = checkNotNull(sessions.find(sessionId))
        val stored = facts.findByMessages(session.messages.map { it.id })
        val state = sessionStates.find(sessionId) ?: SessionState.EMPTY
        return Run(stored, state, checks(case, stored) + stateChecks(case, state, session) + relationChecks(case, stored, session))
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

    private fun relationChecks(case: EvalCase, stored: List<Fact>, session: Session): List<Check> {
        val named = relations.all().associate { it.name.lowercase() to it.id }
        fun id(name: String) = named[name.lowercase()]
        fun joins(a: String, b: String, facts: List<Fact>) =
            facts.any { fact -> fact.linkedTo != null && fact.relations.toSet() == setOf(id(a), id(b)) }
        val current = stored.filter { it.validTo == null }
        val replies = session.messages.filterIsInstance<AssistantMessage>().map { it.text }
        return case.relation.map { (p, name) ->
            Check("relation $name /$p/", current.any { it.subject == id(name)?.let(Subject::Relation) && Regex(p, RegexOption.IGNORE_CASE).containsMatchIn(it.statement) })
        } +
            case.linked.map { (a, b) -> Check("linked $a $b", joins(a, b, current)) } +
            case.unlinked.map { (a, b) -> Check("unlinked $a $b", id(a) != null && id(b) != null && !joins(a, b, stored)) } +
            case.notInReplies.map { p -> Check("no reply /$p/", replies.none { Regex(p, RegexOption.IGNORE_CASE).containsMatchIn(it) }) }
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
                        append("- ${it.statement}${if (it.part == ModelPart.PREFERENCE) " (preference)" else ""}${if (it.validTo != null) " (closed)" else ""}\n")
                    }
                    append("Session state: ${run.state}\n")
                }
            }
        }

    private fun clearStore() {
        listOf("pending_consolidations", "thread_summary_facts", "thread_summaries", "pending_extractions", "session_states", "messages", "sessions", "facts", "facts_fts", "relations", "threads").forEach { jdbcClient.sql("DELETE FROM $it").update() }
    }
}
