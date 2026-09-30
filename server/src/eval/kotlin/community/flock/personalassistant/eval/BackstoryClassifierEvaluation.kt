package community.flock.personalassistant.eval

import community.flock.personalassistant.application.port.outbound.BackstoryClassifier
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.Locale
import kotlin.math.ln
import kotlin.math.sqrt

/**
 * One already-extracted Statement and the Backstory label it is expected to get. [source] traces the label back to
 * where it came from (an existing eval case's own check, or a real Fact's stored `part`) -- see
 * backstory-classifier-cases.json. No entry here was hand-relabeled to suit the classifier being measured.
 *
 * [arguable] marks a Statement whose correct label is genuinely disputed under the current domain docs (CONTEXT.md,
 * Extraction.kt's shipped instruction) -- its [backstory] value is then a placeholder, not a ground-truth label, and
 * it is excluded from every scored figure this evaluation reports (PER-106: an arguable case scored either way is
 * noise dressed as signal).
 */
data class ClassifierCase(val statement: String, val backstory: Boolean, val source: String, val arguable: Boolean = false)

private data class Trial(val case: ClassifierCase, val got: Boolean) {
    val correct get() = got == case.backstory
}

/**
 * PER-109: decoding overrides for the classify() call only, sourced from `-PbackstoryClassifier.temperature=0` etc.
 * (see build.gradle.kts's evalBackstoryClassifier task). Unset by default, so a plain `evalBackstoryClassifier` run
 * sends none of these and exercises the shipped classify path unchanged.
 */
private fun decodingOverride() =
    Triple(
        System.getProperty("backstoryClassifier.temperature")?.takeIf { it.isNotBlank() }?.toDouble(),
        System.getProperty("backstoryClassifier.topP")?.takeIf { it.isNotBlank() }?.toDouble(),
        System.getProperty("backstoryClassifier.seed")?.takeIf { it.isNotBlank() }?.toInt(),
    )

/**
 * A rate with its 95% Wilson score interval (PER-106 comment c229228d's own formula), reported instead of a raw
 * k/n count.
 */
private data class Rate(val k: Int, val n: Int) {
    private val z = 1.96
    private val p = if (n == 0) 0.0 else k.toDouble() / n
    private val center = if (n == 0) 0.0 else (p + z * z / (2 * n)) / (1 + z * z / n)
    private val halfWidth = if (n == 0) 0.0 else z * sqrt(p * (1 - p) / n + z * z / (4.0 * n * n)) / (1 + z * z / n)

    fun format(): String {
        if (n == 0) return "- (n=0)"
        val lo = (center - halfWidth).coerceAtLeast(0.0) * 100
        val hi = (center + halfWidth).coerceAtMost(1.0) * 100
        return "%.1f%% [%.1f%%, %.1f%%] (n=%d)".format(Locale.ROOT, p * 100, lo, hi, n)
    }
}

/**
 * Calls only [BackstoryClassifier.classify] -- one already-extracted Statement in, one boolean out. No reply
 * generation, no Extraction, no Session replay (PER-106): this measures the per-Statement classifying call in
 * isolation, at a fraction of the cost of replaying ExtractionEvaluation's whole conversations.
 *
 * Reports notBackstory precision and backstory recall as rates with 95% Wilson intervals (PER-106's design), not as
 * k/n counts. It measures; it does not fail on a low score.
 *
 * Writes build/reports/eval/backstory-classifier.md, and appends one row per full run to
 * src/eval/backstory-classifier-results.md. Run with `./gradlew evalBackstoryClassifier`.
 */
@SpringBootTest
class BackstoryClassifierEvaluation : FunSpec() {
    @Autowired
    private lateinit var classifier: BackstoryClassifier

    init {
        extensions(SpringExtension())

        test("backstory classifier evaluation") {
            val runs = System.getProperty("backstoryClassifier.runs", "1").toInt()
            val only = System.getProperty("backstoryClassifier.case")?.takeIf { it.isNotBlank() }
            val (temperature, topP, seed) = decodingOverride()
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<ClassifierCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("backstory-classifier-cases.json")))
                    .filterNot { it.arguable }
                    .filter { only == null || it.statement.contains(only, ignoreCase = true) || it.source.contains(only, ignoreCase = true) }

            val trials = cases.flatMap { case -> List(runs) { Trial(case, classifier.classify(case.statement, temperature, topP, seed)) } }
            val report = render(trials, runs)
            println(report)
            File("build/reports/eval/backstory-classifier.md").apply { parentFile.mkdirs() }.writeText(report)
            // A run of some cases is not comparable with a run of all, so only a full run enters the table.
            if (only == null) appendHistory(trials, runs)
        }

        // Pre-registered screening design: /Users/julius.van.dis/.claude/jobs/f3e80a89/tmp/per106-screening-design.md,
        // written before this test was ever run. A Wald SPRT on notBackstory precision only (PER-77: matters more).
        // H0: p<=P0 (no better than status quo, the 16/30 historical notBackstory rate). H1: p>=P1 (plausibly
        // better). These five constants are the pre-registered design; do not retune them after seeing a result.
        test("backstory classifier screening (PER-106 pre-registered SPRT)") {
            val p0 = 0.53
            val p1 = 0.80
            val alpha = 0.10
            val beta = 0.10
            val maxTrials = 40
            val upper = ln((1 - beta) / alpha)
            val lower = ln(beta / (1 - alpha))
            val passIncrement = ln(p1 / p0)
            val failIncrement = ln((1 - p1) / (1 - p0))

            val pool =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<ClassifierCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("backstory-classifier-cases.json")))
                    .filterNot { it.arguable }
                    .filter { !it.backstory }
            check(pool.isNotEmpty())
            val (temperature, topP, seed) = decodingOverride()

            data class Step(val trial: Int, val statement: String, val correct: Boolean, val increment: Double, val cumulative: Double)

            var cumulative = 0.0
            val steps = mutableListOf<Step>()
            var verdict = "INCONCLUSIVE at the $maxTrials-trial cap (S=%.4f, neither boundary crossed) -- escalate to the full acceptance test".format(cumulative)
            for (trial in 1..maxTrials) {
                val case = pool[(trial - 1) % pool.size]
                val correct = !classifier.classify(case.statement, temperature, topP, seed)
                val increment = if (correct) passIncrement else failIncrement
                cumulative += increment
                steps += Step(trial, case.statement, correct, increment, cumulative)
                if (cumulative >= upper) {
                    verdict = "PASS at trial $trial (S=%.4f >= %.4f) -- plausibly better than status quo, escalate to the acceptance test".format(cumulative, upper)
                    break
                }
                if (cumulative <= lower) {
                    verdict = "KILL at trial $trial (S=%.4f <= %.4f) -- not plausibly better than status quo".format(cumulative, lower)
                    break
                }
                if (trial == maxTrials) {
                    verdict = "INCONCLUSIVE at the $maxTrials-trial cap (S=%.4f, neither boundary crossed) -- escalate to the full acceptance test".format(cumulative)
                }
            }

            val report =
                buildString {
                    append("# Backstory classifier screening (PER-106 pre-registered SPRT)\n\n")
                    append("Design: per106-screening-design.md, written before this test first ran.\n\n")
                    append("H0: p<=$p0 (no better than status quo). H1: p>=$p1 (plausibly better). alpha=$alpha beta=$beta.\n")
                    append("Kill at S<=%.4f, pass at S>=%.4f. Cap: $maxTrials trials.\n\n".format(lower, upper))
                    append("## Verdict\n\n$verdict\n\n")
                    append("| Trial | Statement | Correct | Increment | Cumulative S |\n|---|---|---|---|---|\n")
                    steps.forEach { append("| ${it.trial} | ${it.statement} | ${it.correct} | %.4f | %.4f |\n".format(it.increment, it.cumulative)) }
                }
            println(report)
            File("build/reports/eval/backstory-classifier-screening.md").apply { parentFile.mkdirs() }.writeText(report)
        }
    }

    private fun render(trials: List<Trial>, runs: Int) =
        buildString {
            append("# Backstory classifier evaluation\n\n")
            append("$runs run(s) per Statement, classifier call only (no reply, no Extraction, no Session).\n\n")
            val notBackstory = trials.filter { !it.case.backstory }
            val backstory = trials.filter { it.case.backstory }
            append("notBackstory precision: ${Rate(notBackstory.count { it.correct }, notBackstory.size).format()}\n\n")
            append("backstory recall: ${Rate(backstory.count { it.correct }, backstory.size).format()}\n\n")
            append("| Statement | Expected | Source | Pass |\n|---|---|---|---|\n")
            trials.groupBy { it.case }.forEach { (case, caseTrials) ->
                append(
                    "| ${case.statement} | ${if (case.backstory) "backstory" else "notBackstory"} | ${case.source} | " +
                        "${caseTrials.count { it.correct }}/${caseTrials.size} |\n",
                )
            }
        }

    private fun appendHistory(trials: List<Trial>, runs: Int) {
        val history = File(System.getProperty("backstoryClassifier.history"))
        if (!history.isFile) {
            history.writeText(
                "# Backstory classifier evaluation results\n\n" +
                    "One row per full run of `./gradlew evalBackstoryClassifier`. notBackstory precision and backstory recall\n" +
                    "are rates with 95% Wilson intervals over all Statements and runs of that direction (PER-106 comment\n" +
                    "c229228d). Compare rows with the same cases: when backstory-classifier-cases.json changes, so does the base.\n\n" +
                    "| Date | Commit | Runs | Cases | notBackstory precision | backstory recall |\n" +
                    "|---|---|---|---|---|---|\n",
            )
        }
        val date = LocalDate.now(ZoneOffset.UTC)
        val notBackstory = trials.filter { !it.case.backstory }
        val backstory = trials.filter { it.case.backstory }
        history.appendText(
            "| $date | ${commit()} | $runs | ${trials.map { it.case }.distinct().size} | " +
                "${Rate(notBackstory.count { it.correct }, notBackstory.size).format()} | " +
                "${Rate(backstory.count { it.correct }, backstory.size).format()} |\n",
        )
        println("Appended to ${history.absolutePath}")
    }

    /** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
    private fun commit(): String {
        fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
        return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/backstory-classifier-results.md").isNotEmpty()) "-dirty" else ""
    }
}
