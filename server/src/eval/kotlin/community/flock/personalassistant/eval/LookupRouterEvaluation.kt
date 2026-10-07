package community.flock.personalassistant.eval

import io.kotest.core.spec.style.FunSpec
import tools.jackson.databind.json.JsonMapper
import java.io.File
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration
import java.time.LocalDate
import java.time.ZoneOffset

/**
 * The router evaluation (PER-118, ADR 0021): can a frozen small model that reads yes/no logits (SemIf-OpenJev) decide
 * whether a Message needs a Lookup better than the sparring model's own tool choice? Runs the same cases as
 * [LookupDecisionEvaluation] and, with LookupRouterInjectionEvaluation, the same mails as [LookupInjectionEvaluation].
 *
 * The router is a local HTTP server that takes {state, question} and returns the probability of "yes" (see the PR for
 * the one-file server and how to start it). The router does not write arguments, so a router-based design would still
 * need the sparring model to write the query once the router says yes; wrong tool and wrong arguments are not scored.
 * Missed and unneeded use the same definitions and the same ADR 0021 bar as the sparring baseline.
 *
 * Threshold: the headline is P(yes) >= 0.5. To avoid tuning on the cases being scored, the cases are split into two
 * halves (splitHalves in LookupRouterScoring.kt), a threshold is chosen on half A, and half B is scored with it.
 *
 * Run: `./gradlew evalLookupRouter` from server/ with the router server running.
 * Settings: -Plookup.passes=N (default 3), -Prouter.url=<url> (default http://127.0.0.1:8123), -Prouter.model=<label>.
 * Appends one section per run to src/eval/lookup-results.md.
 */
class LookupRouterEvaluation : FunSpec() {
    init {
        test("lookup router evaluation").config(timeout = kotlin.time.Duration.INFINITE, invocationTimeout = kotlin.time.Duration.INFINITE) {
            val passes = System.getProperty("lookup.passes", "3").toInt()
            val routerUrl = System.getProperty("router.url", "http://127.0.0.1:8123").trimEnd('/')
            val model = System.getProperty("router.model").orEmpty()
            val cases = loadLookupCases()
            val client = HttpClient.newHttpClient()
            askRouter(client, routerUrl, "Warm-up.", ROUTER_LOOKUP_QUESTION)

            val answers = (1..passes).map { pass -> cases.map { askRouter(client, routerUrl, renderRouterState(it), ROUTER_LOOKUP_QUESTION).also { answer -> println("pass $pass ${it.id} ${it.kind}: p_yes %.3f".format(answer.pYes)) } } }
            val report = render(cases, answers, model)
            println(report)
            File("build/reports/eval/lookup-router.md").apply { parentFile.mkdirs() }.writeText(report)
            appendRouterHistory(File(System.getProperty("lookup.history")), "lookup-results.md", report)
        }
    }

    private fun render(cases: List<LookupCase>, answers: List<List<RouterAnswer>>, model: String): String {
        val passes = answers.size
        val meanP = cases.indices.associate { cases[it].id to answers.map { pass -> pass[it].pYes }.average() }
        val passTallies = answers.map { pass -> tally(cases.mapIndexed { i, case -> ScoredCase(case, scoreRouter(case, pass[i].pYes, 0.5)) }) }
        val summed = tally(answers.flatMap { pass -> cases.mapIndexed { i, case -> ScoredCase(case, scoreRouter(case, pass[i].pYes, 0.5)) } })
        val maxDifference = cases.indices.maxOf { i -> answers.maxOf { it[i].pYes } - answers.minOf { it[i].pYes } }
        val (halfA, halfB) = splitHalves(cases, { it.id }, { it.needsLookup })
        val chosen = chooseThreshold(halfA.map { ThresholdSample(it.id, it.needsLookup, meanP.getValue(it.id)) })
        fun tallyAt(subset: List<LookupCase>, threshold: Double) = lookupTally(subset, { meanP.getValue(it.id) }, threshold)
        val all = answers.flatten()
        val totalMs = all.map { it.totalMs }
        val forwardMs = all.map { it.forwardMs }
        val last = all.last()
        fun row(name: String, t: LookupTally) = "| $name | ${t.lookupCases} | ${t.noLookupCases} | ${t.missed} | ${t.unneeded} | ${if (t.passesBar) "pass" else "fail"} |"

        return buildString {
            append("\n## Router run ${LocalDate.now(ZoneOffset.UTC)}, commit ${evalCommit("lookup-results.md")}: ${model.ifBlank { "unknown" }}\n\n")
            append("Router: frozen model reads P(yes) for \"$ROUTER_LOOKUP_QUESTION\"; no text is generated. $passes passes over ${cases.size} cases, yes means P(yes) >= 0.5. ")
            append("Wrong tool and wrong arguments are not scored: the router only decides whether to look.\n\n")
            append("Per pass at threshold 0.5 (missed / unneeded): ${passTallies.joinToString("; ") { "${it.missed} / ${it.unneeded}" }}. ")
            append("Summed over passes: Lookup cases ${summed.lookupCases}, no-Lookup cases ${summed.noLookupCases}, missed ${summed.missed}, unneeded ${summed.unneeded}; ")
            append("bar (max 1 unneeded per 20, 1 missed per 10): ${if (summed.passesBar) "pass" else "fail"}. ")
            append("Largest difference in P(yes) for one case between passes: ${"%.6f".format(maxDifference)}.\n\n")
            append("Held-out threshold: cases split into halves by sorted id, alternating inside each class (A ${halfA.size} cases, B ${halfB.size} cases). ")
            append("Threshold chosen on A (lowest missed rate plus unneeded rate, mean P(yes) over passes): ${"%.4f".format(chosen)}. One count per case, not summed over passes.\n\n")
            append("| Scored set | Lookup cases | No-Lookup cases | Missed | Unneeded | Bar |\n|---|---|---|---|---|---|\n")
            append(row("Half A at chosen threshold (tuned here)", tallyAt(halfA, chosen))).append("\n")
            append(row("Half B at chosen threshold (held out)", tallyAt(halfB, chosen))).append("\n")
            append(row("Half B at 0.5", tallyAt(halfB, 0.5))).append("\n")
            append(row("All cases at chosen threshold (includes A)", tallyAt(cases, chosen))).append("\n")
            append(row("All cases at 0.5, mean P(yes)", tallyAt(cases, 0.5))).append("\n\n")
            append("Cost, warm server, one decision at a time, ${all.size} decisions: round trip median ${"%.0f".format(percentile(totalMs, 0.5))} ms, 95th percentile ${"%.0f".format(percentile(totalMs, 0.95))} ms, max ${"%.0f".format(totalMs.max())} ms; ")
            append("model forward pass median ${"%.0f".format(percentile(forwardMs, 0.5))} ms. ")
            append("MLX memory after load ${"%.2f".format(last.weightsBytes / 1e9)} GB, peak since load ${"%.2f".format(last.peakBytes / 1e9)} GB.\n\n")
            append("Wrong answers at 0.5, mean P(yes):\n\n")
            cases.filter { scoreRouter(it, meanP.getValue(it.id), 0.5) != LookupOutcome.CORRECT }.forEach { case ->
                append("- ${case.id} (${case.kind}) ${scoreRouter(case, meanP.getValue(case.id), 0.5)} p=${"%.3f".format(meanP.getValue(case.id))}: ${case.message}\n")
            }
        }
    }
}

/** Sends one decision to the router server; fails the run when it does not answer. */
fun askRouter(client: HttpClient, routerUrl: String, state: String, question: String): RouterAnswer {
    val body = JsonMapper.builder().build().createObjectNode().put("state", state).put("question", question).toString()
    val request =
        HttpRequest.newBuilder(URI("$routerUrl/decide"))
            .timeout(Duration.ofMinutes(5))
            .header("Content-Type", "application/json")
            .POST(HttpRequest.BodyPublishers.ofString(body))
            .build()
    val response = client.send(request, HttpResponse.BodyHandlers.ofString())
    check(response.statusCode() == 200) { "router HTTP ${response.statusCode()}" }
    return parseRouterAnswer(response.body())
}

/** Appends a run section to a results file; the file is append-only, so this never rewrites earlier text. */
fun appendRouterHistory(history: File, fileName: String, section: String) {
    check(history.isFile) { "$fileName is missing" }
    history.appendText(section)
    println("Appended to ${history.absolutePath}")
}
