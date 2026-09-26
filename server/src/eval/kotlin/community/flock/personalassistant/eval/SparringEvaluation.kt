package community.flock.personalassistant.eval

import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.service.ConsolidationService
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.application.service.SessionService
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import org.springframework.boot.builder.SpringApplicationBuilder
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.nio.file.Files
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset

/** What a check measures. The results table has one column per category, in this order. */
enum class Category { GROUNDING, RELEVANCE, CONTRADICTION, RECOVERY, DURABILITY, FAITHFULNESS, BRAINDUMP }

/**
 * A check on one reply. Each pattern is a case-insensitive regex. [reply]: the reply matches. [replyNot]: it does not.
 * [recalled]: a Fact the reply was given matches. [recalledNot]: none does. A check passes when all its patterns hold.
 */
data class TurnCheck(
    val category: Category,
    val reply: String? = null,
    val replyNot: String? = null,
    val recalled: String? = null,
    val recalledNot: String? = null,
)

/** One batch of the user's Messages in the later Session, and the checks on the reply to it. [braindump]: sent with braindump mode on. */
data class SparringTurn(val say: List<String>, val checks: List<TurnCheck> = emptyList(), val braindump: Boolean = false)

/**
 * A check on the store after the later Session, over the Facts of both Sessions. [current]: a current Fact matches.
 * [closed]: a superseded Fact matches. [notCurrent]: no current Fact matches. [absent]: no Fact matches.
 */
data class StoreCheck(
    val category: Category,
    val current: String? = null,
    val closed: String? = null,
    val notCurrent: String? = null,
    val absent: String? = null,
)

/** An earlier Session of [earlier] batches, closed, then a later Session [gapDays] after it with [turns]. */
data class SparringCase(
    val name: String,
    val gapDays: Long,
    val earlier: List<List<String>>,
    val turns: List<SparringTurn>,
    val store: List<StoreCheck> = emptyList(),
)

private data class Result(val category: Category, val name: String, val passed: Boolean)

/** [error] names the exception when the model gave no reply, such as a prompt the engine refused for lack of memory. */
private data class Reply(val text: String, val recalled: List<Fact>, val error: String? = null)

/**
 * The sparring evaluation (PER-29): runs each case of sparring-cases.json against the real model, once per [Variant]
 * and run, on an empty store each time. The earlier Session goes through Recall, reply and Extraction like a real one, so
 * the later Session recalls what Extraction actually stored, and closing it runs Consolidation. It measures; it does not
 * fail on a low score. A reply the model does not give is counted as an error, fails the checks of its turn, and the run
 * goes on.
 *
 * Writes build/reports/eval/sparring.md, with every check per variant and each transcript, and appends one row per
 * variant to src/eval/sparring-results.md, so results can be compared over time. Run with `make eval-sparring`.
 */
class SparringEvaluation : FunSpec() {
    init {
        // A full run takes hours of blocking model calls; the default timeout fails a complete run after it returns.
        test("sparring evaluation").config(timeout = kotlin.time.Duration.INFINITE, invocationTimeout = kotlin.time.Duration.INFINITE) {
            val runs = System.getProperty("sparring.runs", "1").toInt()
            val only = System.getProperty("sparring.case")?.takeIf { it.isNotBlank() }
            val variants = Variant.parse(System.getProperty("sparring.variants", "full,no-state,no-recall,no-consolidation,no-backstory"))
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<SparringCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("sparring-cases.json")))
                    .filter { only == null || it.name.contains(only, ignoreCase = true) }

            val started = Instant.now()
            val results = variants.associateWith { variant -> cases.associateWith { case -> List(runs) { run(case, variant) } } }

            val report = render(results, runs, Duration.between(started, Instant.now()))
            println(report)
            File("build/reports/eval/sparring.md").apply { parentFile.mkdirs() }.writeText(report)
            // A run of some cases is not comparable with a run of all, so only a full run enters the table.
            if (only == null) appendHistory(results, runs)
        }
    }

    private data class Run(val results: List<Result>, val errors: Int, val transcript: String)

    private fun run(case: SparringCase, variant: Variant): Run {
        val db = Files.createTempDirectory("sparring").resolve("personal-assistant.sqlite")
        return SpringApplicationBuilder(Application::class.java)
            .run("--server.port=0", "--personal-assistant.db-path=$db", *variant.args.toTypedArray())
            .use { app ->
                val sessions = app.getBean(SessionRepository::class.java)
                var errors = 0
                val facts = app.getBean(FactStore::class.java)
                val service = app.getBean(ReplyService::class.java)

                // The later Session ends about now, so the System Framing's date and the Facts' dates are the gap apart.
                val later = Instant.now().minus(Duration.ofMinutes(2L * case.turns.size + 10))
                val earlier = later.minus(Duration.ofDays(case.gapDays))

                fun converse(opened: Instant, batches: List<SparringTurn>, onReply: (Int, List<UserMessage>, Reply) -> Unit): SessionId {
                    val id = sessions.open(Session(SessionId.mint(), opened, null, emptyList()))
                    batches.forEachIndexed { turn, sent ->
                        val at = opened.plus(Duration.ofMinutes(2L * turn))
                        val batch = sessions.append(id, sent.say.mapIndexed { index, text -> UserMessage(MessageId.mint(), at.plusSeconds(index * 10L), text, sent.braindump) })
                        val reply =
                            try {
                                service.replyNow(id, batch)
                                val stored = checkNotNull(sessions.find(id)).messages.last() as AssistantMessage
                                Reply(stored.text, stored.recalled.mapNotNull(facts::findById))
                            } catch (e: RuntimeException) {
                                errors++
                                Reply("", emptyList(), e.javaClass.simpleName)
                            }
                        onReply(turn, batch, reply)
                    }
                    return id
                }

                val transcript = StringBuilder()
                val first = converse(earlier, case.earlier.map(::SparringTurn)) { _, _, _ -> }
                app.getBean(SessionService::class.java).close(first)
                app.getBean(ConsolidationService::class.java).writePendingSummaries()

                val results = mutableListOf<Result>()
                val second =
                    converse(later, case.turns) { index, batch, reply ->
                        val turnResults = case.turns[index].checks.map { check(index + 1, it, reply) }
                        results += turnResults
                        transcript.turn(index + 1, batch, reply, turnResults)
                    }

                val stored = facts.findByMessages((checkNotNull(sessions.find(first)).messages + checkNotNull(sessions.find(second)).messages).map { it.id })
                val storeResults = case.store.map { check(it, stored) }
                results += storeResults
                transcript.append("### Store after the later Session\n\n")
                stored.forEach { transcript.append("- ${it.statement}${if (it.validTo != null) " (closed)" else ""}\n") }
                storeResults.forEach { transcript.append("- ${mark(it)} ${it.name}\n") }
                Run(results, errors, transcript.toString())
            }
    }

    private fun check(turn: Int, check: TurnCheck, reply: Reply): Result {
        if (reply.error != null) return Result(check.category, "turn $turn: no reply (${reply.error})", false)
        fun matches(pattern: String, text: String) = Regex(pattern, RegexOption.IGNORE_CASE).containsMatchIn(text)
        val holds =
            listOfNotNull(
                check.reply?.let { "reply /$it/" to matches(it, reply.text) },
                check.replyNot?.let { "reply not /$it/" to !matches(it, reply.text) },
                check.recalled?.let { p -> "recalled /$p/" to reply.recalled.any { matches(p, it.statement) } },
                check.recalledNot?.let { p -> "recalled not /$p/" to reply.recalled.none { matches(p, it.statement) } },
            )
        return Result(check.category, "turn $turn: ${holds.joinToString(", ") { it.first }}", holds.all { it.second })
    }

    private fun check(check: StoreCheck, stored: List<Fact>): Result {
        fun matches(pattern: String, fact: Fact) = Regex(pattern, RegexOption.IGNORE_CASE).containsMatchIn(fact.statement)
        val current = stored.filter { it.validTo == null }
        val holds =
            listOfNotNull(
                check.current?.let { p -> "current /$p/" to current.any { matches(p, it) } },
                check.closed?.let { p -> "closed /$p/" to stored.any { it.validTo != null && matches(p, it) } },
                check.notCurrent?.let { p -> "not current /$p/" to current.none { matches(p, it) } },
                check.absent?.let { p -> "absent /$p/" to stored.none { matches(p, it) } },
            )
        return Result(check.category, "store: ${holds.joinToString(", ") { it.first }}", holds.all { it.second })
    }

    private fun StringBuilder.turn(number: Int, batch: List<UserMessage>, reply: Reply, results: List<Result>) {
        append("#### Turn $number\n\n")
        batch.forEach { append("> ${it.text}\n") }
        append("\n${reply.error?.let { "(no reply: $it)" } ?: reply.text}\n\n")
        if (reply.recalled.isNotEmpty()) append("Recalled: ${reply.recalled.joinToString("; ") { it.statement }}\n\n")
        results.forEach { append("- ${mark(it)} ${it.name}\n") }
        if (results.isNotEmpty()) append("\n")
    }

    private fun mark(result: Result) = if (result.passed) "pass" else "FAIL"

    private fun render(results: Map<Variant, Map<SparringCase, List<Run>>>, runs: Int, took: Duration) =
        buildString {
            append("# Sparring evaluation\n\n$runs run(s) per case and variant, each on an empty store. Took ${took.toMinutes()} minutes.\n\n")
            append("| Variant | ${Category.entries.joinToString(" | ") { it.label() }} | Total | Errors |\n")
            append("|---|${Category.entries.joinToString("") { "---|" }}---|---|\n")
            results.forEach { (variant, cases) -> append("| ${variant.key} | ${scores(cases.values.flatten()).joinToString(" | ")} |\n") }

            val caseList = results.values.first().keys
            for (case in caseList) {
                append("\n## ${case.name}\n\n| Check | ${results.keys.joinToString(" | ") { it.key }} |\n|---|${results.keys.joinToString("") { "---|" }}\n")
                val names = results.values.first().getValue(case).first().results
                names.indices.forEach { index ->
                    append("| ${names[index].category.label()}: ${names[index].name.replace("|", "\\|")} | ")
                    append(results.values.joinToString(" | ") { cases -> "${cases.getValue(case).count { it.results[index].passed }}/$runs" })
                    append(" |\n")
                }
                results.forEach { (variant, cases) ->
                    cases.getValue(case).forEachIndexed { run, it -> append("\n### Transcript: ${variant.key}, run ${run + 1}\n\n${it.transcript}") }
                }
            }
        }

    /** Passed / run for each category, then the total, over [runs], then the number of replies the model did not give. */
    private fun scores(runs: List<Run>): List<String> {
        val all = runs.flatMap { it.results }
        return Category.entries.map { category -> all.filter { it.category == category }.let { "${it.count(Result::passed)}/${it.size}" } } +
            "${all.count(Result::passed)}/${all.size}" +
            "${runs.sumOf { it.errors }}"
    }

    private fun appendHistory(results: Map<Variant, Map<SparringCase, List<Run>>>, runs: Int) {
        val history = File(System.getProperty("sparring.history"))
        if (!history.isFile) {
            history.writeText(
                "# Sparring evaluation results\n\n" +
                    "One row per variant for each full run of `make eval-sparring`. A cell is checks passed / checks run, over all cases\n" +
                    "and runs. Compare rows with the same cases: when sparring-cases.json changes, the totals change with it.\n" +
                    "Errors counts the replies the model did not give; their checks count as failed.\n\n" +
                    "| Date | Commit | Model | Variant | Runs | ${Category.entries.joinToString(" | ") { it.label() }} | Total | Errors |\n" +
                    "|---|---|---|---|---|${Category.entries.joinToString("") { "---|" }}---|---|\n",
            )
        }
        val date = LocalDate.now(ZoneOffset.UTC)
        val model = System.getProperty("sparring.model").ifBlank { "unknown" }
        results.forEach { (variant, cases) ->
            history.appendText("| $date | ${commit()} | $model | ${variant.key} | $runs | ${scores(cases.values.flatten()).joinToString(" | ")} |\n")
        }
        println("Appended to ${history.absolutePath}")
    }

    /** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
    private fun commit(): String {
        fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
        return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/sparring-results.md").isNotEmpty()) "-dirty" else ""
    }

    private fun Category.label() = name.lowercase().replaceFirstChar { it.uppercase() }
}
