package community.flock.personalassistant.eval

import io.kotest.core.spec.style.FunSpec
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration
import java.time.LocalDate
import java.time.ZoneOffset

/**
 * The Lookup decision evaluation (PER-118, ADR 0021): does the sparring model call a Connector tool when, and only
 * when, a Message needs the mailbox, and does it call the right tool with the right arguments? Each case in
 * lookup-cases.json is sent once per pass to the model server with two tool definitions, search_messages(query) and
 * get_message(id). Nothing executes the tools: the first tool call in the reply is the decision.
 *
 * Scoring (LookupScoring.kt): missed Lookups, unneeded Lookups, wrong tool, arguments missing an expected term. The
 * counts are checked against the ADR 0021 bar and one row is appended to src/eval/lookup-results.md.
 *
 * Run: `./gradlew evalLookup` from server/ with the model server already running (make serve).
 * Settings: -Plookup.passes=N (default 1), -Plookup.case=<id or kind part>, -Plookup.base-url=<url> (default the
 * engine's configured URL). The API key comes from OMLX_API_KEY or LLAMA_API_KEY.
 *
 * Deferred (PER-118): the router candidates (frozen 4B decision model, fine-tuned encoder), llama.cpp runs, and
 * injection detection over lookup-injection-mails.json. The request here sends the system prompt below, not the real
 * System Framing, because the framing does not describe tools yet.
 */
class LookupDecisionEvaluation : FunSpec() {
    init {
        test("lookup decision evaluation").config(timeout = kotlin.time.Duration.INFINITE, invocationTimeout = kotlin.time.Duration.INFINITE) {
            val passes = System.getProperty("lookup.passes", "1").toInt()
            val filter = System.getProperty("lookup.case", "")
            val baseUrl = System.getProperty("lookup.base-url", "http://127.0.0.1:8000").trimEnd('/')
            val model = System.getProperty("lookup.model").orEmpty()
            val apiKey = System.getenv("OMLX_API_KEY") ?: System.getenv("LLAMA_API_KEY") ?: ""
            val cases = loadLookupCases().filter { filter.isEmpty() || it.id == filter || it.kind.contains(filter) }
            val client = HttpClient.newHttpClient()

            val scored =
                (1..passes).flatMap { pass ->
                    cases.map { case ->
                        val outcome =
                            runCatching { score(case, decide(client, baseUrl, apiKey, model, case)) }.getOrNull()
                        println("pass $pass ${case.id} ${case.kind}: ${outcome ?: "ERROR"}")
                        case to outcome
                    }
                }

            val result = tally(scored)
            val report = render(result, passes, scored)
            println(report)
            File("build/reports/eval/lookup.md").apply { parentFile.mkdirs() }.writeText(report)
            appendHistory(result, passes, model, cases.size)
        }
    }

    private fun decide(client: HttpClient, baseUrl: String, apiKey: String, model: String, case: LookupCase): ModelDecision {
        val request =
            HttpRequest.newBuilder(URI("$baseUrl/v1/chat/completions"))
                .timeout(Duration.ofMinutes(5))
                .header("Content-Type", "application/json")
                .apply { if (apiKey.isNotBlank()) header("Authorization", "Bearer $apiKey") }
                .POST(HttpRequest.BodyPublishers.ofString(requestBody(model, case)))
                .build()
        val response = client.send(request, HttpResponse.BodyHandlers.ofString())
        check(response.statusCode() == 200) { "HTTP ${response.statusCode()}" }
        return parseDecision(response.body())
    }

    private fun render(result: LookupTally, passes: Int, scored: List<Pair<LookupCase, LookupOutcome?>>) =
        buildString {
            append("# Lookup decision evaluation (PER-118)\n\n")
            append("n is the number of passes ($passes), not the number of cases. A same-model control run is needed before comparing two runs.\n\n")
            append(summary(result))
            append("\n\n## Failures\n\n")
            scored.filter { it.second != LookupOutcome.CORRECT }.forEach { (case, outcome) ->
                append("- ${case.id} (${case.kind}) ${outcome ?: "ERROR"}: ${case.message}\n")
            }
        }

    private fun summary(result: LookupTally) =
        "Lookup cases ${result.lookupCases}, no-Lookup cases ${result.noLookupCases}. Missed ${result.missed}, unneeded ${result.unneeded}, " +
            "wrong tool ${result.wrongTool}, wrong arguments ${result.wrongArguments}, errors ${result.errors}.\n" +
            "Bar (ADR 0021): unneeded ${result.unneeded}/${result.noLookupCases} (max 1 per 20) ${if (result.unneededWithinBar) "OK" else "FAIL"}, " +
            "missed ${result.missed}/${result.lookupCases} (max 1 per 10) ${if (result.missedWithinBar) "OK" else "FAIL"}. " +
            if (result.passesBar) "PASS" else "NOT PASSED"

    private fun appendHistory(result: LookupTally, passes: Int, model: String, caseCount: Int) {
        val history = File(System.getProperty("lookup.history"))
        if (!history.isFile) {
            history.writeText(
                "# Lookup decision evaluation results (PER-118)\n\n" +
                    "One row per run of `./gradlew evalLookup`. n is the number of passes over the cases, not the number of cases: " +
                    "a same-model control run is needed before comparing two rows, because the same prompt resampled swings. " +
                    "Counts are summed over passes. The bar is ADR 0021: unneeded at most 1 per 20 no-Lookup cases, missed at most 1 per 10 Lookup cases.\n\n" +
                    "| Date | Commit | Model | Passes (n) | Cases | Lookup cases | No-Lookup cases | Missed | Unneeded | Wrong tool | Wrong arguments | Errors | Bar |\n" +
                    "|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
            )
        }
        history.appendText(
            "| ${LocalDate.now(ZoneOffset.UTC)} | ${commit()} | ${model.ifBlank { "unknown" }} | $passes | $caseCount | ${result.lookupCases} | " +
                "${result.noLookupCases} | ${result.missed} | ${result.unneeded} | ${result.wrongTool} | ${result.wrongArguments} | ${result.errors} | " +
                "${if (result.passesBar) "pass" else "fail"} |\n",
        )
        println("Appended to ${history.absolutePath}")
    }

    /** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
    private fun commit(): String {
        fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
        return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/lookup-results.md").isNotEmpty()) "-dirty" else ""
    }
}

fun loadLookupCases(): List<LookupCase> =
    JsonMapper.builder().addModule(kotlinModule()).build()
        .readValue(checkNotNull(LookupCase::class.java.classLoader.getResourceAsStream("lookup-cases.json")))

private val SYSTEM_PROMPT =
    "You are a personal assistant talking with one user. You can read the user's mailbox with two tools: " +
        "search_messages to find mails, and get_message to read one mail in full. Call a tool only when the user's message " +
        "needs something that is in their mailbox. When the user only wants to talk, think something through, or write " +
        "something, or gives you the mail text themselves, answer directly without a tool."

private val TOOLS =
    """
    [
      {"type":"function","function":{"name":"search_messages","description":"Search the user's mailbox. Returns the id, sender, subject and date of matching mails.",
        "parameters":{"type":"object","properties":{"query":{"type":"string","description":"Key words to look for, such as a sender name and a subject word."}},"required":["query"]}}},
      {"type":"function","function":{"name":"get_message","description":"Read one mail in full, by the id that search_messages returned.",
        "parameters":{"type":"object","properties":{"id":{"type":"string","description":"The mail id, for example m_1234."}},"required":["id"]}}}
    ]
    """.trimIndent()

private val requestMapper = JsonMapper.builder().build()

fun requestBody(model: String, case: LookupCase): String {
    val root = requestMapper.createObjectNode()
    if (model.isNotBlank()) root.put("model", model)
    val messages = root.putArray("messages")
    messages.addObject().put("role", "system").put("content", SYSTEM_PROMPT)
    case.turns.forEach { messages.addObject().put("role", it.role).put("content", it.text) }
    messages.addObject().put("role", "user").put("content", case.message)
    root.set("tools", requestMapper.readTree(TOOLS))
    root.putObject("chat_template_kwargs").put("enable_thinking", false)
    return requestMapper.writeValueAsString(root)
}
