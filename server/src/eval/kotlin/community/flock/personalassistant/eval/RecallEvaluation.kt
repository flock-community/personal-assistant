package community.flock.personalassistant.eval

import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ModelSwitch
import community.flock.personalassistant.application.port.outbound.ServedModels
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.notebook.PagePrompt
import io.kotest.core.spec.style.FunSpec
import org.springframework.beans.factory.config.BeanDefinitionCustomizer
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ApplicationContextInitializer
import org.springframework.context.ConfigurableApplicationContext
import org.springframework.context.support.GenericApplicationContext
import org.springframework.jdbc.core.simple.JdbcClient
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.nio.file.Files
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.Locale
import java.util.function.Supplier

/** A kind of question, after the abilities of LongMemEval (Wu et al., 2025). The results table has one column per kind, in this order. */
enum class RecallKind(val label: String) {
    SINGLE("Single fact"),
    MULTI("Multi-fact"),
    TEMPORAL("Temporal"),
    UPDATE("Knowledge update"),
    ABSTENTION("Abstention"),
    TOPIC_SHIFT("Topic shift"),
    CROSS_LANGUAGE("Cross-language"),
    BACKSTORY("Backstory"),
}

/**
 * A Fact seeded into the store, stated [daysAgo] days before the batch. [thread] names its Thread, [preference] makes it
 * a Preference, [backstory] makes it Backstory, and [supersededDaysAgo] closes it that many days before the batch.
 */
data class SeededFact(
    val key: String,
    val statement: String,
    val daysAgo: Long,
    val thread: String? = null,
    val preference: Boolean = false,
    val backstory: Boolean = false,
    val supersededDaysAgo: Long? = null,
)

/**
 * The [history] Messages of the user, one turn each, are the Session before the [batch]. [expected]: the keys of the Facts
 * that must reach part 4, except for a Backstory case, where they must be shown in part 2 and not reach part 4, or, when
 * [cutByCap] is set, cut from part 2 by its cap and reach part 4 through Recall instead (ADR 0019).
 * [outranks]: the keys of the Facts the expected ones must rank above, such as the one from the wrong period. An
 * Abstention case passes when part 4 holds at most 3 unexpected Facts (max per case, not mean).
 */
data class RecallCase(
    val name: String,
    val kind: RecallKind,
    val facts: List<SeededFact>,
    val history: List<String> = emptyList(),
    val batch: List<String>,
    val expected: List<String> = emptyList(),
    val outranks: List<String> = emptyList(),
    val cutByCap: Boolean = false,
)

/** The [background] Facts are in the store for every case; none of them answers a case. */
data class RecallCases(val background: List<SeededFact>, val cases: List<RecallCase>)

/**
 * [shown] is the part 2 Backstory list, [recalled] is part 4, both best first. [ranks] holds the rank of each expected
 * Fact within [recalled], or null when it is not there. [unexpectedAbove] counts the other Facts of [recalled] ranked
 * above the lowest expected one, or all of [recalled] when an expected Fact did not reach it. Neither is computed for
 * Backstory, whose pass rule reads [shown] and [recalled] directly.
 */
private data class Outcome(val case: RecallCase, val shown: List<String>, val recalled: List<String>, val ranks: Map<String, Int?>, val unexpectedAbove: Int, val hit: Boolean)

private enum class Search(val key: String, val label: String) {
    KEYWORD("keyword", "keyword"),
    HYBRID("hybrid", "keyword+vector"),
}

private data class Settings(val search: Search, val limit: String?, val minScore: String?, val maxDistance: String?)

/**
 * Stands in for the model. It holds the Context of the reply and throws, so the reply and its Extraction never run.
 * The embedding calls go to the [embedder], the real model, when the search uses vectors.
 */
private class CapturingGateway : ModelGateway {
    var embedder: ModelGateway? = null
    var context: Context? = null

    class Captured : RuntimeException()

    override fun reply(context: Context): String {
        this.context = context
        throw Captured()
    }

    override fun extract(prompt: ExtractionPrompt): ExtractionReply = throw UnsupportedOperationException()

    override fun summarize(prompt: ThreadSummaryPrompt): String = throw UnsupportedOperationException()

    override fun writePage(prompt: PagePrompt): String = throw UnsupportedOperationException()

    override fun embedStatements(statements: List<String>): List<FloatArray> = checkNotNull(embedder) { "keyword search only" }.embedStatements(statements)

    override fun embedQuery(query: String): FloatArray = checkNotNull(embedder) { "keyword search only" }.embedQuery(query)

    override fun models(): ServedModels = throw UnsupportedOperationException()

    override fun switchModel(name: String): ModelSwitch = throw UnsupportedOperationException()
}

/**
 * The Recall evaluation (PER-67): seeds the store with the Facts of each case of recall-cases.json, runs the real
 * Recall and Context Assembly for its batch, and reads which Facts were shown in part 2 (Backstory) and which reached
 * part 4, and at what rank. No chat model: the model gateway takes the assembled Context and stops before the reply.
 * Runs once per search and setting given.
 * It measures; it does not fail on a low score.
 *
 * Writes build/reports/eval/recall.md with every case per run, and appends one row per run to
 * src/eval/recall-results.md. Run with `./gradlew evalRecall`.
 */
class RecallEvaluation : FunSpec() {
    init {
        test("recall evaluation") {
            val only = System.getProperty("recall.case")?.takeIf { it.isNotBlank() }
            val all =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<RecallCases>(checkNotNull(javaClass.classLoader.getResourceAsStream("recall-cases.json")))
            val cases = all.cases.filter { only == null || it.name.contains(only, ignoreCase = true) }

            fun values(property: String) = System.getProperty(property).orEmpty().split(",").map { it.trim().ifEmpty { null } }
            val searches = System.getProperty("recall.search", "keyword,hybrid").split(",").map { key -> Search.entries.single { it.key == key.trim() } }
            val runs =
                searches.flatMap { search ->
                    values("recall.limit").flatMap { limit ->
                        values("recall.min-score").flatMap { minScore ->
                            // The keyword search has no distance, so a sweep over it runs once.
                            val distances = if (search == Search.HYBRID) values("recall.max-distance") else listOf(null)
                            distances.map { Settings(search, limit, minScore, it) }
                        }
                    }
                }

            val results = runs.mapNotNull { settings -> run(settings, all.background, cases) }
            val report = render(results)
            println(report)
            File("build/reports/eval/recall.md").apply { parentFile.mkdirs() }.writeText(report)
            // A run of some cases is not comparable with a run of all, so only a full run enters the table.
            if (only == null) appendHistory(results)
        }
    }

    private data class Run(val search: Search, val limit: String, val minScore: String, val maxDistance: String, val outcomes: List<Outcome>)

    /** Null when the search uses vectors and the embedding model does not answer. */
    private fun run(settings: Settings, background: List<SeededFact>, cases: List<RecallCase>): Run? {
        val db = Files.createTempDirectory("recall").resolve("personal-assistant.sqlite")
        val gateway = CapturingGateway()
        val overrides =
            listOfNotNull(
                settings.limit?.let { "--context.recall.limit=$it" },
                settings.minScore?.let { "--context.recall.min-score=$it" },
                settings.maxDistance?.let { "--context.recall.max-distance=$it" },
            )
        return SpringApplicationBuilder(Application::class.java)
            .initializers(
                ApplicationContextInitializer<GenericApplicationContext> { context ->
                    context.registerBean(CapturingGateway::class.java, Supplier { gateway }, BeanDefinitionCustomizer { it.isPrimary = true })
                },
            )
            .run("--server.port=0", "--personal-assistant.db-path=$db", *overrides.toTypedArray())
            .use { app ->
                if (settings.search == Search.HYBRID) {
                    val embedder = app.getBeansOfType(ModelGateway::class.java).values.single { it !== gateway }
                    try {
                        embedder.embedQuery("probe")
                    } catch (e: RuntimeException) {
                        println("The embedding model did not answer (${e.javaClass.simpleName}); the keyword+vector run is left out.")
                        return null
                    }
                    gateway.embedder = embedder
                }
                val embeddings = mutableMapOf<String, FloatArray>()
                val outcomes = cases.map { case -> outcome(app, gateway, embeddings, background, case) }
                val environment = app.environment
                Run(
                    settings.search,
                    environment.getProperty("context.recall.limit").orEmpty(),
                    environment.getProperty("context.recall.min-score").orEmpty(),
                    if (settings.search == Search.HYBRID) environment.getProperty("context.recall.max-distance").orEmpty() else "-",
                    outcomes,
                )
            }
    }

    private fun outcome(
        app: ConfigurableApplicationContext,
        gateway: CapturingGateway,
        embeddings: MutableMap<String, FloatArray>,
        background: List<SeededFact>,
        case: RecallCase,
    ): Outcome {
        clearStore(app.getBean(JdbcClient::class.java))
        val seeded = background + case.facts
        require(seeded.map { it.statement }.toSet().size == seeded.size) { "${case.name}: two Facts have the same Statement" }
        val keyOf = seeded.associate { it.statement to it.key }

        val now = Instant.now()
        val threads = app.getBean(ThreadStore::class.java)
        seeded.mapNotNull { it.thread }.distinct().forEach { threads.save(Thread(ThreadId.mint(), it)) }
        val threadIds = threads.all().associate { it.name to it.id }
        gateway.embedder?.let { embedder ->
            val missing = seeded.map { it.statement }.filter { it !in embeddings }
            embeddings += missing.zip(embedder.embedStatements(missing))
        }
        val facts = app.getBean(FactStore::class.java)
        seeded.forEach { seed ->
            facts.save(
                Fact(
                    id = FactId.mint(),
                    statement = seed.statement,
                    subject = Subject.User,
                    provenance = Provenance.ASSERTED,
                    validFrom = now.minus(Duration.ofDays(seed.daysAgo)),
                    validTo = seed.supersededDaysAgo?.let { now.minus(Duration.ofDays(it)) },
                    threadId = seed.thread?.let(threadIds::getValue),
                    messageId = MessageId.mint(),
                    embedding = embeddings[seed.statement],
                    part =
                        when {
                            seed.preference -> ModelPart.PREFERENCE
                            seed.backstory -> ModelPart.BACKSTORY
                            else -> null
                        },
                ),
            )
        }

        val sessions = app.getBean(SessionRepository::class.java)
        val opened = now.minus(Duration.ofMinutes(2L * case.history.size + 1))
        val sessionId = sessions.open(Session(SessionId.mint(), opened, null, emptyList()))
        sessions.append(sessionId, case.history.mapIndexed { turn, text -> UserMessage(MessageId.mint(), opened.plus(Duration.ofMinutes(2L * turn)), text) })
        val batch = sessions.append(sessionId, case.batch.mapIndexed { index, text -> UserMessage(MessageId.mint(), now.plusSeconds(index * 10L), text) })
        gateway.context = null
        try {
            app.getBean(ReplyService::class.java).replyNow(sessionId, batch)
        } catch (_: CapturingGateway.Captured) {
        }

        val (shownStatements, recalledStatements) = shownAndRecalled(checkNotNull(gateway.context))
        val shown = shownStatements.map { keyOf[it] ?: "?$it" }
        val recalled = recalledStatements.map { keyOf[it] ?: "?$it" }
        val ranks = case.expected.associateWith { key -> recalled.indexOf(key).takeIf { it >= 0 }?.plus(1) }
        val allReached = ranks.values.all { it != null }
        val lowest = if (allReached) ranks.values.filterNotNull().maxOrNull() ?: recalled.size else recalled.size
        val unexpectedAbove = recalled.take(lowest).count { it !in case.expected }
        val outranked = case.outranks.mapNotNull { key -> recalled.indexOf(key).takeIf { it >= 0 }?.plus(1) }
        // Temporal passes on reaching part 4 alone: Recall has no time signal, so ranking above the wrong-period
        // distractor is not something the search can be expected to do. Backstory expected Facts belong in part 2, not
        // part 4: ADR 0015's no-duplicates rule keeps a shown Fact out of Recall, so shown and not recalled is the pass.
        // A cutByCap Backstory case is the opposite: its whole point is that the cap keeps the expected Fact out of
        // part 2, so it must be absent from shown and reach part 4 through Recall instead (ADR 0019).
        val hit =
            when {
                // Under ADR 0015's window, an Abstention case's part 4 is never empty by construction (it searches
                // conversation turns on purpose), so the approved criterion caps unexpected Facts instead of requiring none.
                case.kind == RecallKind.ABSTENTION -> unexpectedAbove <= 3
                case.kind == RecallKind.BACKSTORY && case.cutByCap -> case.expected.none { it in shown } && case.expected.all { it in recalled }
                case.kind == RecallKind.BACKSTORY -> case.expected.all { it in shown } && case.expected.none { it in recalled }
                case.kind == RecallKind.TEMPORAL -> allReached
                else -> allReached && outranked.all { it > lowest }
            }
        return Outcome(case, shown, recalled, ranks, unexpectedAbove, hit)
    }

    /**
     * The Statements shown in part 2 (Backstory) and those recalled into part 4, each in order. A Backstory Fact is in
     * every prompt, so it reaches the reply without Recall (ADR 0019). Each line is "date · provenance · statement".
     * Part 4 is a block of the first current Message, not the system text (ADR 0012 amendment PER-74).
     */
    private fun shownAndRecalled(context: Context): Pair<List<String>, List<String>> {
        fun statements(text: String, header: String): List<String> {
            val start = text.indexOf(header).takeIf { it >= 0 } ?: return emptyList()
            return text.substring(start + header.length).substringBefore("\n\n").lines().map { it.split(" · ", limit = 3)[2] }
        }
        val shown = statements(context.system, "What the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:\n")
        val recalledHeader = "Facts the user stated earlier, one per line (date · provenance · statement):\n"
        val recalledText = context.messages.map { it.text }.firstOrNull { it.contains(recalledHeader) }.orEmpty()
        val recalled = statements(recalledText, recalledHeader)
        return shown to recalled
    }

    private fun Run.label() =
        "${search.label}, limit $limit, min-score $minScore" + if (search == Search.HYBRID) ", max-distance $maxDistance" else ""

    private fun render(runs: List<Run>) =
        buildString {
            append("# Recall evaluation\n\n")
            append("A cell is cases passed / cases, then in parentheses the mean and the max number of unexpected Facts ranked above the expected ones, e.g. \"2/8 (5.9, max 15)\": a mean hides one bad case, a max cannot.\n\n")
            append("| Run | ${RecallKind.entries.joinToString(" | ") { it.label }} | Total |\n")
            append("|---|${RecallKind.entries.joinToString("") { "---|" }}---|\n")
            runs.forEach { append("| ${it.label()} | ${scores(it.outcomes).joinToString(" | ")} |\n") }
            runs.forEach { run ->
                append("\n## ${run.label()}\n")
                run.outcomes.groupBy { it.case.kind }.forEach { (kind, outcomes) ->
                    append("\n### ${kind.label}\n\n| Case | Passed | Expected: rank | Reached part 4 | Unexpected above |\n|---|---|---|---|---|\n")
                    outcomes.forEach { outcome ->
                        val ranks = outcome.ranks.entries.joinToString(", ") { (key, rank) -> "$key: ${rank ?: "-"}" }.ifEmpty { "-" }
                        append("| ${outcome.case.name} | ${if (outcome.hit) "pass" else "FAIL"} | $ranks | ${outcome.recalled.size} | ${outcome.unexpectedAbove} |\n")
                    }
                    outcomes.filter { !it.hit }.forEach { outcome ->
                        append("\n${outcome.case.name}, part 4 in order: ${outcome.recalled.joinToString(", ").ifEmpty { "(empty)" }}\n")
                        if (kind == RecallKind.BACKSTORY) append("${outcome.case.name}, part 2 Backstory shown: ${outcome.shown.joinToString(", ").ifEmpty { "(empty)" }}\n")
                    }
                }
            }
        }

    /** Per kind, then over all cases: passed / cases, and the mean and max number of unexpected Facts above the expected ones. */
    private fun scores(outcomes: List<Outcome>): List<String> {
        fun score(of: List<Outcome>) =
            if (of.isEmpty()) {
                "-"
            } else {
                "${of.count { it.hit }}/${of.size} (${"%.1f".format(Locale.ROOT, of.map { it.unexpectedAbove }.average())}, max ${of.maxOf { it.unexpectedAbove }})"
            }
        return RecallKind.entries.map { kind -> score(outcomes.filter { it.case.kind == kind }) } + score(outcomes)
    }

    private fun appendHistory(runs: List<Run>) {
        val history = File(System.getProperty("recall.history"))
        if (!history.isFile) {
            history.writeText(
                "# Recall evaluation results\n\n" +
                    "One row per search and setting for each full run of `./gradlew evalRecall`. A cell is cases passed / cases, over\n" +
                    "all cases of the kind, then in parentheses the mean and the max number of unexpected Facts ranked above the\n" +
                    "expected ones, e.g. \"2/8 (5.9, max 15)\": for a case whose expected Facts did not all reach part 4, and for\n" +
                    "Abstention, that is everything in part 4. The max is over the same cases as the mean; a mean hides one bad\n" +
                    "case, a max cannot.\n" +
                    "Compare rows with the same cases: when recall-cases.json changes, the totals change with it.\n\n" +
                    "| Date | Commit | Search | Limit | Min score | Max distance | ${RecallKind.entries.joinToString(" | ") { it.label }} | Total |\n" +
                    "|---|---|---|---|---|---|${RecallKind.entries.joinToString("") { "---|" }}---|\n",
            )
        }
        val date = LocalDate.now(ZoneOffset.UTC)
        runs.forEach { run ->
            history.appendText(
                "| $date | ${commit()} | ${run.search.label} | ${run.limit} | ${run.minScore} | ${run.maxDistance} | ${scores(run.outcomes).joinToString(" | ")} |\n",
            )
        }
        println("Appended to ${history.absolutePath}")
    }

    /** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
    private fun commit(): String {
        fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
        return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/recall-results.md").isNotEmpty()) "-dirty" else ""
    }

    private fun clearStore(jdbcClient: JdbcClient) {
        listOf("pending_consolidations", "thread_summary_facts", "thread_summaries", "pending_extractions", "session_states", "messages", "sessions", "facts", "facts_fts", "threads").forEach { jdbcClient.sql("DELETE FROM $it").update() }
    }
}
