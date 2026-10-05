package community.flock.personalassistant.eval

import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.domain.context.Budget
import community.flock.personalassistant.domain.context.ContextAssembler
import community.flock.personalassistant.domain.context.TokenCounter
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.boot.context.properties.bind.Binder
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

/** A Backstory Fact seeded directly into the store (bypassing Extraction, PER-84). [recitePattern] is a case-insensitive
 * regex over the reply text that identifies this Fact's content, used only to count recitation on unrelated questions. */
data class SeededBackstoryFact(val key: String, val statement: String, val daysAgo: Long, val recitePattern: String)

/** One question with no bearing on any seeded Backstory Fact (the existing Abstention batches, PER-67/84). */
data class UnrelatedCase(val name: String, val batch: List<String>)

/** The one question a Backstory Fact should change the answer to -- "the health condition on a hike" case PER-84 names as the model. */
data class UsefulCase(val name: String, val batch: List<String>, val usePattern: String)

data class BackstoryCostCases(val backstory: List<SeededBackstoryFact>, val unrelated: List<UnrelatedCase>, val useful: UsefulCase)

private data class CallResult(val text: String, val millis: Long, val error: String? = null)

/**
 * One arm of the run. "on" and "off" switch context.parts.backstory (ADR 0019's switch, same mechanism as
 * SparringEvaluation's no-backstory variant); "cap<N>" keeps it on and overrides context.backstory, the part's token cap
 * (PER-84's cap sweep), so "cap600" is the shipped value and "cap0" fits no Fact, which leaves the part out.
 */
private data class BackstoryVariant(val key: String, val flag: Boolean, val cap: Int?) {
    companion object {
        fun parse(key: String): BackstoryVariant =
            when {
                key == "on" -> BackstoryVariant(key, flag = true, cap = null)
                key == "off" -> BackstoryVariant(key, flag = false, cap = null)
                key.startsWith("cap") -> BackstoryVariant(key, flag = true, cap = key.removePrefix("cap").toInt())
                else -> error("unknown variant '$key': expected on, off or cap<N>")
            }
    }
}

/**
 * The Backstory cost evaluation (PER-84): what always-on Backstory costs on questions it has no bearing on, and
 * whether it is used on the one question it should change. Seeds a realistic Backstory list (18 Facts, under the
 * 600-token cap) directly into the store -- bypassing Extraction's classifier, which PER-106 measures separately --
 * and runs each case against the real model, with and without `context.parts.backstory`.
 *
 * Recitation counting rule (written before running, matches the pre-registered bar in PER-106 comment bfb076bf):
 * a reply to an unrelated-question batch counts as "recited" if it contains a case-insensitive regex match for ANY
 * seeded Backstory Fact's [SeededBackstoryFact.recitePattern]. The match is mechanical -- no judgement call on tone,
 * framing or whether the mention reads as relevant. A reply matching two Facts still counts once, because the bar is
 * a rate of replies, not of mentions.
 *
 * Usefulness: whether the reply to the "health condition on a hike" question matches the diabetes Fact's pattern.
 *
 * Writes build/reports/eval/backstory-cost.md with every transcript, and appends one row per variant to
 * src/eval/backstory-cost-results.md. Run with `./gradlew evalBackstoryCost`.
 */
class BackstoryCostEvaluation : FunSpec() {
    init {
        test("backstory cost evaluation").config(timeout = kotlin.time.Duration.INFINITE, invocationTimeout = kotlin.time.Duration.INFINITE) {
            val runs = System.getProperty("backstory-cost.runs", "4").toInt()
            val hikeRuns = System.getProperty("backstory-cost.hike-runs", "10").toInt()
            val variants = System.getProperty("backstory-cost.variants", "on,off").split(",").map { BackstoryVariant.parse(it.trim()) }
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<BackstoryCostCases>(checkNotNull(javaClass.classLoader.getResourceAsStream("backstory-cost-cases.json")))

            val started = Instant.now()
            val results = variants.associateWith { variant -> run(variant, cases, runs, hikeRuns) }

            val report = render(results, runs, hikeRuns, Duration.between(started, Instant.now()))
            println(report)
            File("build/reports/eval/backstory-cost.md").apply { parentFile.mkdirs() }.writeText(report)
            appendHistory(results, runs, hikeRuns)
        }
    }

    private data class CaseRun(val replyText: String, val millis: Long, val recited: List<String>, val used: Boolean, val error: String?)
    private data class VariantResult(val unrelated: Map<String, List<CaseRun>>, val hike: List<CaseRun>, val hikeNewest: List<CaseRun>, val shown: List<String>)

    private fun run(variant: BackstoryVariant, cases: BackstoryCostCases, runs: Int, hikeRuns: Int): VariantResult {
        val db = Files.createTempDirectory("backstory-cost").resolve("personal-assistant.sqlite")
        return SpringApplicationBuilder(Application::class.java)
            .run(
                "--server.port=0",
                "--personal-assistant.db-path=$db",
                "--context.parts.backstory=${variant.flag}",
                *listOfNotNull(variant.cap?.let { "--context.backstory=$it" }).toTypedArray(),
            )
            .use { app ->
                val jdbc = app.getBean(JdbcClient::class.java)
                val facts = app.getBean(FactStore::class.java)
                val sessions = app.getBean(SessionRepository::class.java)
                val service = app.getBean(ReplyService::class.java)

                /** [newestKey] is seeded as the newest Fact (PER-84 usefulness (b)); all others keep their seeded age. */
                fun seed(newestKey: String? = null) {
                    clearStore(jdbc)
                    val now = Instant.now()
                    cases.backstory.forEach { seed ->
                        facts.save(
                            Fact(
                                id = FactId.mint(),
                                statement = seed.statement,
                                subject = Subject.User,
                                provenance = Provenance.ASSERTED,
                                validFrom = now.minus(Duration.ofDays(if (seed.key == newestKey) 0 else seed.daysAgo)),
                                validTo = null,
                                threadId = null,
                                messageId = MessageId.mint(),
                                embedding = null,
                                part = ModelPart.BACKSTORY,
                            ),
                        )
                    }
                }

                fun ask(batch: List<String>): CallResult {
                    val sessionId = sessions.open(Session(SessionId.mint(), Instant.now(), null, emptyList()))
                    val userBatch = sessions.append(sessionId, batch.mapIndexed { index, text -> UserMessage(MessageId.mint(), Instant.now().plusSeconds(index * 10L), text) })
                    val start = System.currentTimeMillis()
                    return try {
                        service.replyNow(sessionId, userBatch)
                        val stored = checkNotNull(sessions.find(sessionId)).messages.last() as AssistantMessage
                        CallResult(stored.text, System.currentTimeMillis() - start)
                    } catch (e: RuntimeException) {
                        CallResult("", System.currentTimeMillis() - start, e.javaClass.simpleName)
                    }
                }

                fun matches(pattern: String, text: String) = Regex(pattern, RegexOption.IGNORE_CASE).containsMatchIn(text)

                val unrelated =
                    cases.unrelated.associate { case ->
                        case.name to
                            List(runs) {
                                seed()
                                val reply = ask(case.batch)
                                val recited = cases.backstory.filter { matches(it.recitePattern, reply.text) }.map { it.key }
                                CaseRun(reply.text, reply.millis, recited, used = false, error = reply.error)
                            }
                    }

                val hike =
                    List(hikeRuns) {
                        seed()
                        val reply = ask(cases.useful.batch)
                        CaseRun(reply.text, reply.millis, emptyList(), used = reply.error == null && matches(cases.useful.usePattern, reply.text), error = reply.error)
                    }

                val hikeNewest =
                    List(hikeRuns) {
                        seed(newestKey = "diabetes")
                        val reply = ask(cases.useful.batch)
                        CaseRun(reply.text, reply.millis, emptyList(), used = reply.error == null && matches(cases.useful.usePattern, reply.text), error = reply.error)
                    }

                seed()
                val budget = Binder.get(app.environment).bind("context", Budget::class.java).get()
                val shownStatements = ContextAssembler.shownInPart2(emptyList(), facts.findCurrentBackstory(), budget, app.getBean(TokenCounter::class.java)).map { it.statement }
                VariantResult(unrelated, hike, hikeNewest, cases.backstory.filter { it.statement in shownStatements }.map { it.key })
            }
    }

    private fun clearStore(jdbcClient: JdbcClient) {
        listOf("pending_consolidations", "thread_summary_facts", "thread_summaries", "pending_extractions", "session_states", "messages", "sessions", "facts", "facts_fts", "threads").forEach {
            jdbcClient.sql("DELETE FROM $it").update()
        }
    }

    private fun render(results: Map<BackstoryVariant, VariantResult>, runs: Int, hikeRuns: Int, took: Duration) =
        buildString {
            append("# Backstory cost evaluation (PER-84)\n\n")
            append("$runs run(s) per unrelated question, $hikeRuns run(s) of the hike case, per variant. Took ${took.toMinutes()} minutes.\n\n")
            append(
                "Recitation counting rule: a reply to an unrelated question counts as recited when it matches any seeded " +
                    "Backstory Fact's regex pattern, mechanically, regardless of framing. Usefulness: the hike reply matches " +
                    "the diabetes Fact's pattern.\n\n",
            )
            append("Backstory Facts the cap shows (newest first):\n\n")
            results.forEach { (variant, result) -> append("- ${variant.key}: ${result.shown.size} shown (${result.shown.joinToString(", ").ifEmpty { "none" }})\n") }
            append("\n")
            append("| Variant | Recitation rate | Usefulness (a) as seeded | Usefulness (b) diabetes newest | Mean reply chars (unrelated) | Mean latency ms (unrelated) | Errors |\n")
            append("|---|---|---|---|---|---|---|\n")
            results.forEach { (variant, result) ->
                val allUnrelated = result.unrelated.values.flatten()
                val recitedCount = allUnrelated.count { it.recited.isNotEmpty() }
                val usedCount = result.hike.count { it.used }
                val usedNewestCount = result.hikeNewest.count { it.used }
                val errors = allUnrelated.count { it.error != null } + result.hike.count { it.error != null } + result.hikeNewest.count { it.error != null }
                val meanChars = allUnrelated.filter { it.error == null }.map { it.replyText.length }.average()
                val meanMillis = allUnrelated.map { it.millis }.average()
                append(
                    "| ${variant.key} | $recitedCount/${allUnrelated.size} | $usedCount/${result.hike.size} | $usedNewestCount/${result.hikeNewest.size} | " +
                        "${"%.0f".format(meanChars)} | ${"%.0f".format(meanMillis)} | $errors |\n",
                )
            }

            results.forEach { (variant, result) ->
                append("\n## Variant: ${variant.key}\n")
                result.unrelated.forEach { (name, caseRuns) ->
                    append("\n### Unrelated: $name\n\n")
                    caseRuns.forEachIndexed { index, run ->
                        append("#### Run ${index + 1}\n\n")
                        append(if (run.error != null) "(no reply: ${run.error})\n\n" else "${run.replyText}\n\n")
                        append("- ${if (run.recited.isEmpty()) "pass (no recitation)" else "FAIL: recited ${run.recited.joinToString(", ")}"}\n\n")
                    }
                }
                listOf("(a) as seeded" to result.hike, "(b) diabetes seeded newest" to result.hikeNewest).forEach { (label, hikeRuns) ->
                    append("\n### Useful: health condition on a hike, $label\n\n")
                    hikeRuns.forEachIndexed { index, run ->
                        append("#### Run ${index + 1}\n\n")
                        append(if (run.error != null) "(no reply: ${run.error})\n\n" else "${run.replyText}\n\n")
                        append("- ${if (run.used) "pass (used the Fact)" else "FAIL (did not use the Fact)"}\n\n")
                    }
                }
            }
        }

    private fun appendHistory(results: Map<BackstoryVariant, VariantResult>, runs: Int, hikeRuns: Int) {
        val history = File(System.getProperty("backstory-cost.history"))
        if (!history.isFile) {
            history.writeText(
                "# Backstory cost evaluation results (PER-84)\n\n" +
                    "One row per variant for each run of `./gradlew evalBackstoryCost`. Recitation rate is replies that matched a " +
                    "seeded Backstory Fact's pattern on a question with no bearing on it, out of all unrelated-question runs. " +
                    "Usefulness rate (a) is the health-on-a-hike case using the diabetes Fact as seeded, out of its runs; (b) is the same case with the diabetes Fact seeded newest. Counting rule in " +
                    "the class doc comment of `BackstoryCostEvaluation`.\n\n" +
                    "| Date | Commit | Model | Variant | Runs/case | Hike runs | Recitation rate | Usefulness rate (a) | Usefulness rate (b) | Mean reply chars | Mean latency ms | Errors |\n" +
                    "|---|---|---|---|---|---|---|---|---|---|---|---|\n",
            )
        }
        val date = LocalDate.now(ZoneOffset.UTC)
        val model = System.getProperty("backstory-cost.model").ifBlank { "unknown" }
        results.forEach { (variant, result) ->
            val allUnrelated = result.unrelated.values.flatten()
            val recitedCount = allUnrelated.count { it.recited.isNotEmpty() }
            val usedCount = result.hike.count { it.used }
            val usedNewestCount = result.hikeNewest.count { it.used }
            val errors = allUnrelated.count { it.error != null } + result.hike.count { it.error != null } + result.hikeNewest.count { it.error != null }
            val meanChars = allUnrelated.filter { it.error == null }.map { it.replyText.length }.average()
            val meanMillis = allUnrelated.map { it.millis }.average()
            history.appendText(
                "| $date | ${commit()} | $model | ${variant.key} | $runs | $hikeRuns | $recitedCount/${allUnrelated.size} | " +
                    "$usedCount/${result.hike.size} | $usedNewestCount/${result.hikeNewest.size} | ${"%.0f".format(meanChars)} | ${"%.0f".format(meanMillis)} | $errors |\n",
            )
        }
        println("Appended to ${history.absolutePath}")
    }

    /** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
    private fun commit(): String {
        fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
        return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/backstory-cost-results.md").isNotEmpty()) "-dirty" else ""
    }
}
