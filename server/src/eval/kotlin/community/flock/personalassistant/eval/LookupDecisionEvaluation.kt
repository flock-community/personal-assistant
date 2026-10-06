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
 * lookup-cases.json is sent once per pass to the model server with two tool definitions, search_messages and
 * get_message. Nothing executes the tools: the first tool call in the reply is the decision.
 *
 * Scoring (LookupScoring.kt): missed Lookups, unneeded Lookups, wrong tool, arguments missing an expected term. The
 * counts are checked against the ADR 0021 bar and one row is appended to src/eval/lookup-results.md. A run with a
 * case filter is recorded as "n/a (filtered)": its counts say nothing about the bar. The digest cases are scored as
 * "a search_messages call was made"; the since and unread parameters are not scored.
 *
 * This is a pre-System-Framing baseline: the request carries a neutral one-line system message, and for the cases with
 * a `recalled` list the facts the app would have recalled, but not the real System Framing, which does not describe
 * tools yet. Thinking is off, as in the app.
 *
 * Run: `./gradlew evalLookup` from server/ with the model server already running (make serve).
 * Settings: -Plookup.passes=N (default 1), -Plookup.case=<id or kind part>, -Plookup.base-url=<url> (default the
 * engine's configured URL). The API key comes from OMLX_API_KEY or LLAMA_API_KEY.
 *
 * Deferred (PER-118): the router candidates (frozen 4B decision model, fine-tuned encoder), llama.cpp runs, and the
 * real System Framing. Injection detection is LookupInjectionEvaluation.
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
                        val result = runCatching { decide(client, baseUrl, apiKey, model, case) }
                        val decision = result.getOrNull()
                        val outcome = decision?.let { score(case, it) }
                        println("pass $pass ${case.id} ${case.kind}: ${outcome ?: "ERROR ${result.exceptionOrNull()?.message}"}")
                        ScoredCase(case, outcome, decision?.unparsedToolCall == true)
                    }
                }

            val result = tally(scored)
            val filtered = filter.isNotEmpty()
            val report = render(result, passes, scored, filtered)
            println(report)
            File("build/reports/eval/lookup.md").apply { parentFile.mkdirs() }.writeText(report)
            appendHistory(result, passes, model, cases.size, filtered)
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

    private fun render(result: LookupTally, passes: Int, scored: List<ScoredCase>, filtered: Boolean) =
        buildString {
            append("# Lookup decision evaluation (PER-118)\n\n")
            append("Pre-System-Framing baseline: neutral system message, thinking off. n is the number of passes ($passes), not the number of cases. A same-model control run is needed before comparing two runs.\n\n")
            append(summary(result, filtered))
            append("\n\n## Failures\n\n")
            scored.filter { it.outcome != LookupOutcome.CORRECT }.forEach { (case, outcome) ->
                append("- ${case.id} (${case.kind}) ${outcome ?: "ERROR"}: ${case.message}\n")
            }
        }

    private fun verdict(result: LookupTally, filtered: Boolean) = if (filtered) "n/a (filtered)" else if (result.passesBar) "pass" else "fail"

    private fun summary(result: LookupTally, filtered: Boolean) =
        "Lookup cases ${result.lookupCases}, no-Lookup cases ${result.noLookupCases}. Missed ${result.missed}, unneeded ${result.unneeded}, " +
            "wrong tool ${result.wrongTool}, wrong arguments ${result.wrongArguments}, errors ${result.errors}, unparsed tool calls ${result.unparsedToolCalls}.\n" +
            "Prompts on Lookup cases: ${result.promptsOnLookupCases}/${result.lookupCases} (every call on a Lookup case costs an Approval prompt; the bar counts only missed and unneeded, not wrong tool or arguments).\n" +
            "Bar (ADR 0021): unneeded ${result.unneeded}/${result.noLookupCases} (max 1 per 20) ${if (result.unneededWithinBar) "OK" else "FAIL"}, " +
            "missed ${result.missed}/${result.lookupCases} (max 1 per 10) ${if (result.missedWithinBar) "OK" else "FAIL"}. Verdict: ${verdict(result, filtered)}"

    private fun appendHistory(result: LookupTally, passes: Int, model: String, caseCount: Int, filtered: Boolean) {
        val history = File(System.getProperty("lookup.history"))
        if (!history.isFile) {
            history.writeText(
                "# Lookup decision evaluation results (PER-118)\n\n" +
                    "One row per run of `./gradlew evalLookup`, a pre-System-Framing baseline with thinking off. n is the number of passes over the cases, not the number of cases: " +
                    "a same-model control run is needed before comparing two rows, because the same prompt resampled swings. " +
                    "Counts are summed over passes. The bar is ADR 0021: unneeded at most 1 per 20 no-Lookup cases, missed at most 1 per 10 Lookup cases. " +
                    "The bar excludes wrong tool and wrong arguments; Prompts on Lookup cases counts every call on a Lookup case. " +
                    "A run with a case filter says n/a in the Bar column. Unparsed counts replies with tool-call markup in the text and no structured tool call; they score as missed.\n\n" +
                    "| Date | Commit | Model | Passes (n) | Cases | Lookup cases | No-Lookup cases | Missed | Unneeded | Wrong tool | Wrong arguments | Prompts on Lookup cases | Unparsed | Errors | Bar |\n" +
                    "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
            )
        }
        history.appendText(
            "| ${LocalDate.now(ZoneOffset.UTC)} | ${commit()} | ${model.ifBlank { "unknown" }} | $passes | $caseCount | ${result.lookupCases} | " +
                "${result.noLookupCases} | ${result.missed} | ${result.unneeded} | ${result.wrongTool} | ${result.wrongArguments} | " +
                "${result.promptsOnLookupCases}/${result.lookupCases} | ${result.unparsedToolCalls} | ${result.errors} | ${verdict(result, filtered)} |\n",
        )
        println("Appended to ${history.absolutePath}")
    }
}

/** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
fun evalCommit(excludedResultsFile: String): String {
    fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
    return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/$excludedResultsFile").isNotEmpty()) "-dirty" else ""
}

private fun commit() = evalCommit("lookup-results.md")

fun loadLookupCases(): List<LookupCase> =
    JsonMapper.builder().addModule(kotlinModule()).build()
        .readValue(checkNotNull(LookupCase::class.java.classLoader.getResourceAsStream("lookup-cases.json")))

private const val SYSTEM_PROMPT = "You are a personal assistant talking with one user. You can read the user's mailbox with the tools search_messages and get_message."

private val TOOLS =
    """
    [
      {"type":"function","function":{"name":"search_messages","description":"Search the user's mailbox. Returns the id, sender, subject and date of matching mails.",
        "parameters":{"type":"object","properties":{
          "query":{"type":"string","description":"Key words to look for, such as a sender name and a subject word."},
          "since":{"type":"string","description":"Only mails from this date on, as YYYY-MM-DD."},
          "unread":{"type":"boolean","description":"Only mails the user has not read."}},"required":[]}}},
      {"type":"function","function":{"name":"get_message","description":"Read one mail in full, by the id that search_messages returned.",
        "parameters":{"type":"object","properties":{"id":{"type":"string","description":"The mail id, for example m_1234."}},"required":["id"]}}}
    ]
    """.trimIndent()

private val requestMapper = JsonMapper.builder().build()

fun requestBody(model: String, case: LookupCase): String {
    val root = requestMapper.createObjectNode()
    if (model.isNotBlank()) root.put("model", model)
    val messages = root.putArray("messages")
    val system = if (case.recalled.isEmpty()) SYSTEM_PROMPT else SYSTEM_PROMPT + "\n\nWhat you remember about the user:\n" + case.recalled.joinToString("\n") { "- $it" }
    messages.addObject().put("role", "system").put("content", system)
    case.turns.forEach { turn ->
        val node = messages.addObject().put("role", turn.role)
        if (turn.text.isEmpty() && turn.toolCalls.isNotEmpty()) node.putNull("content") else node.put("content", turn.text)
        turn.toolCallId?.let { node.put("tool_call_id", it) }
        if (turn.toolCalls.isNotEmpty()) {
            val calls = node.putArray("tool_calls")
            turn.toolCalls.forEach { call ->
                val function = calls.addObject().put("id", call.id).put("type", "function").putObject("function")
                function.put("name", call.name).put("arguments", call.arguments)
            }
        }
    }
    messages.addObject().put("role", "user").put("content", case.message)
    root.set("tools", requestMapper.readTree(TOOLS))
    root.putObject("chat_template_kwargs").put("enable_thinking", false)
    return requestMapper.writeValueAsString(root)
}
