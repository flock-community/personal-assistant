package community.flock.personalassistant.eval

import community.flock.personalassistant.Application
import community.flock.personalassistant.adapter.outbound.inference.ChatCompletionRequest
import community.flock.personalassistant.adapter.outbound.inference.ChatMessage
import community.flock.personalassistant.adapter.outbound.inference.ChatTemplateKwargs
import community.flock.personalassistant.adapter.outbound.inference.OmlxProperties
import community.flock.personalassistant.adapter.outbound.inference.extractionRequest
import community.flock.personalassistant.adapter.outbound.inference.parseExtraction
import community.flock.personalassistant.adapter.outbound.inference.replyRequest
import community.flock.personalassistant.adapter.outbound.inference.threadSummaryRequest
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.service.ConsolidationService
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.application.service.SessionService
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import org.springframework.beans.factory.config.BeanPostProcessor
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ConfigurableApplicationContext
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.concurrent.CopyOnWriteArrayList

/** The Mac the benchmark ran on, read with sysctl, sw_vers and brew. "unknown" when a command gives nothing. */
private data class Machine(val chip: String, val memoryGb: String, val macos: String, val wiredLimitMb: String, val omlx: String) {
    companion object {
        fun read() =
            Machine(
                chip = command("sysctl", "-n", "machdep.cpu.brand_string"),
                memoryGb = command("sysctl", "-n", "hw.memsize").toLongOrNull()?.let { "${it / (1L shl 30)} GB" } ?: "unknown",
                macos = command("sw_vers", "-productVersion"),
                // 0 is the macOS default, about 75% of memory.
                wiredLimitMb = command("sysctl", "-n", "iogpu.wired_limit_mb"),
                omlx = command("brew", "list", "--versions", "omlx").substringAfter(" "),
            )

        private fun command(vararg args: String): String =
            try {
                val process = ProcessBuilder(*args).redirectErrorStream(true).start()
                val output = process.inputStream.bufferedReader().readText().trim()
                output.takeIf { process.waitFor() == 0 && it.isNotEmpty() } ?: "unknown"
            } catch (e: IOException) {
                "unknown"
            }
    }
}

/** The calls of one Session, and the replies the model did not give. */
private data class SessionCalls(val title: String, val calls: List<TimedCall>, val errors: Int)

/**
 * Answers the backend's reply, Extraction and summary calls with streamed requests to oMLX and keeps their timings.
 * Embeddings go to the real gateway.
 */
private class TimedModel : ModelGateway, BeanPostProcessor {
    val calls = CopyOnWriteArrayList<TimedCall>()
    private lateinit var properties: OmlxProperties
    private lateinit var real: ModelGateway
    private val completions by lazy { StreamedCompletions(properties.baseUrl) }

    override fun postProcessAfterInitialization(bean: Any, beanName: String): Any =
        when (bean) {
            is OmlxProperties -> bean.also { properties = it }
            is ModelGateway -> this.also { real = bean }
            else -> bean
        }

    /** Loads the chat and the embedding model, so the first measured call does not include loading them. */
    fun warmUp() {
        completions.send("warm-up", ChatCompletionRequest(properties.model, listOf(ChatMessage("user", "Say OK.")), ChatTemplateKwargs(false)))
        try {
            real.embedQuery("warm-up")
        } catch (e: RuntimeException) {
            println("The embedding model did not answer the warm-up (${e.javaClass.simpleName}); Recall uses the keyword search only.")
        }
    }

    override fun reply(context: Context) = send("reply", replyRequest(properties.model, context, properties.enableThinking))

    override fun extract(prompt: ExtractionPrompt) = parseExtraction(send("extraction", extractionRequest(properties.model, prompt)))

    override fun summarize(prompt: ThreadSummaryPrompt) = send("summary", threadSummaryRequest(properties.model, prompt))

    override fun embedStatements(statements: List<String>) = real.embedStatements(statements)

    override fun embedQuery(query: String) = real.embedQuery(query)

    private fun send(kind: String, request: ChatCompletionRequest): String {
        val (text, call) = completions.send(kind, request)
        calls += call
        return text
    }
}

/**
 * Times the model calls of real Sessions on the oMLX server `make serve` runs. Each case of sparring-cases.json runs
 * like in the sparring evaluation: the earlier Session, Consolidation, then the later Session, through the real Recall,
 * Context Assembly and Extraction. Each call is sent streamed, so the time to the first token is measured; the app
 * itself does not stream, so what the user waits for is the total time of the reply call.
 *
 * Writes build/reports/eval/inference-bench.md with every call, and appends one row to src/eval/inference-results.md
 * that names the Mac, the oMLX version, the model and a label for the server settings. Run with `make bench-inference`.
 */
class InferenceBenchmark : FunSpec() {
    init {
        test("inference benchmark").config(timeout = kotlin.time.Duration.INFINITE, invocationTimeout = kotlin.time.Duration.INFINITE) {
            val runs = System.getProperty("bench.runs", "1").toInt()
            val label = System.getProperty("bench.label").orEmpty().ifBlank { "default" }
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<SparringCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("sparring-cases.json")))
            val machine = Machine.read()

            val started = Instant.now()
            val sessions = List(runs) { cases.flatMap(::run) }.flatten()
            val report = render(machine, label, runs, sessions, Duration.between(started, Instant.now()))
            println(report)
            File("build/reports/eval/inference-bench.md").apply { parentFile.mkdirs() }.writeText(report)
            appendHistory(machine, label, runs, sessions)
        }
    }

    private fun run(case: SparringCase): List<SessionCalls> {
        val db = Files.createTempDirectory("inference-bench").resolve("personal-assistant.sqlite")
        val model = TimedModel()
        return SpringApplicationBuilder(Application::class.java)
            .initializers({ context: ConfigurableApplicationContext -> context.beanFactory.addBeanPostProcessor(model) })
            .run("--server.port=0", "--personal-assistant.db-path=$db")
            .use { app ->
                model.warmUp()
                val sessions = app.getBean(SessionRepository::class.java)
                val service = app.getBean(ReplyService::class.java)
                val later = Instant.now().minus(Duration.ofMinutes(2L * case.turns.size + 10))
                val earlier = later.minus(Duration.ofDays(case.gapDays))

                fun converse(title: String, opened: Instant, batches: List<List<String>>, after: (SessionId) -> Unit = {}): SessionCalls {
                    model.calls.clear()
                    var errors = 0
                    val id = sessions.open(Session(SessionId.mint(), opened, null, emptyList()))
                    batches.forEachIndexed { turn, texts ->
                        val at = opened.plus(Duration.ofMinutes(2L * turn))
                        try {
                            service.replyNow(id, sessions.append(id, texts.mapIndexed { index, text -> UserMessage(MessageId.mint(), at.plusSeconds(index * 10L), text) }))
                        } catch (e: RuntimeException) {
                            errors++
                            println("$title, turn ${turn + 1}: no reply (${e.javaClass.simpleName})")
                        }
                    }
                    after(id)
                    return SessionCalls(title, model.calls.toList(), errors)
                }

                listOf(
                    converse("${case.name} · earlier Session", earlier, case.earlier) { id ->
                        app.getBean(SessionService::class.java).close(id)
                        app.getBean(ConsolidationService::class.java).writePendingSummaries()
                    },
                    converse("${case.name} · later Session", later, case.turns.map { it.say }),
                )
            }
    }

    private fun render(machine: Machine, label: String, runs: Int, sessions: List<SessionCalls>, took: Duration) =
        buildString {
            append("# Inference benchmark\n\n")
            append("| Mac | Memory | macOS | Wired limit (MB) | oMLX | Model | Label | Runs | Took |\n|---|---|---|---|---|---|---|---|---|\n")
            append("| ${machine.chip} | ${machine.memoryGb} | ${machine.macos} | ${machine.wiredLimitMb} | ${machine.omlx} | ${model()} | $label | $runs | ${took.toMinutes()} min |\n\n")
            append("Times are measured by the client, streamed. Prefill is the prompt tokens not taken from the cache, per second until ")
            append("the first token. Generation is the output tokens after the first, per second after the first.\n\n")
            append("## Summary\n\n")
            append("| Call | Calls | First token, median ms | Total, median ms | Total, max ms | Prefill, median tok/s | Generation, median tok/s | Cached share |\n")
            append("|---|---|---|---|---|---|---|---|\n")
            sessions.flatMap { it.calls }.groupBy { it.kind }.forEach { (kind, calls) ->
                append("| $kind | ${calls.size} | ${median(calls.mapNotNull { it.firstTokenMs?.toDouble() })} | ${median(calls.map { it.totalMs.toDouble() })} ")
                append("| ${calls.maxOf { it.totalMs }} | ${median(calls.mapNotNull { it.prefillPerSecond })} | ${median(calls.mapNotNull { it.generationPerSecond })} | ${cachedShare(calls)} |\n")
            }
            sessions.forEach { session ->
                append("\n## ${session.title}\n\n")
                if (session.errors > 0) append("${session.errors} replies not given.\n\n")
                append("| # | Call | Prompt tokens | Cached | Output tokens | First token ms | Total ms | Prefill tok/s | Generation tok/s |\n")
                append("|---|---|---|---|---|---|---|---|---|\n")
                session.calls.forEachIndexed { index, call ->
                    append("| ${index + 1} | ${call.kind} | ${call.promptTokens ?: "-"} | ${call.cachedTokens ?: "-"} | ${call.outputTokens ?: "-"} ")
                    append("| ${call.firstTokenMs ?: "-"} | ${call.totalMs} | ${format(call.prefillPerSecond)} | ${format(call.generationPerSecond)} |\n")
                }
            }
        }

    private fun appendHistory(machine: Machine, label: String, runs: Int, sessions: List<SessionCalls>) {
        val history = File(System.getProperty("bench.history"))
        if (!history.isFile) {
            history.writeText(
                "# Inference benchmark results\n\n" +
                    "One row per run of `make bench-inference`. Medians over every call of that type; times in ms, measured by the client.\n" +
                    "The label names the server settings of the run. Compare rows from the same Mac, model and sparring-cases.json.\n\n" +
                    "| Date | Commit | Mac | Memory | Wired limit (MB) | oMLX | Model | Label | Runs | Reply first token | Reply total | " +
                    "Reply generation tok/s | Extraction total | Cached share | Errors |\n" +
                    "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
            )
        }
        val calls = sessions.flatMap { it.calls }
        val replies = calls.filter { it.kind == "reply" }
        val extractions = calls.filter { it.kind == "extraction" }
        history.appendText(
            "| ${LocalDate.now(ZoneOffset.UTC)} | ${commit()} | ${machine.chip} | ${machine.memoryGb} | ${machine.wiredLimitMb} | ${machine.omlx} | ${model()} | $label | $runs " +
                "| ${median(replies.mapNotNull { it.firstTokenMs?.toDouble() })} | ${median(replies.map { it.totalMs.toDouble() })} " +
                "| ${median(replies.mapNotNull { it.generationPerSecond })} | ${median(extractions.map { it.totalMs.toDouble() })} " +
                "| ${cachedShare(calls)} | ${sessions.sumOf { it.errors }} |\n",
        )
        println("Appended to ${history.absolutePath}")
    }

    private fun model() = System.getProperty("omlx.model").orEmpty().ifBlank { "unknown" }

    private fun median(values: List<Double>) = if (values.isEmpty()) "-" else format(values.sorted()[values.size / 2])

    private fun format(value: Double?) = value?.let { "%.0f".format(it) } ?: "-"

    /** The share of prompt tokens the engine took from its cache, over the calls that report both counts. */
    private fun cachedShare(calls: List<TimedCall>): String {
        val reported = calls.filter { it.promptTokens != null && it.cachedTokens != null }
        val prompt = reported.sumOf { it.promptTokens!! }
        return if (prompt == 0) "-" else "%.0f%%".format(100.0 * reported.sumOf { it.cachedTokens!! } / prompt)
    }

    /** The short commit, with "-dirty" when the working tree has changes, so a row names the code it measured. */
    private fun commit(): String {
        fun git(vararg args: String) = ProcessBuilder("git", *args).redirectErrorStream(true).start().inputStream.bufferedReader().readText().trim()
        return git("rev-parse", "--short", "HEAD") + if (git("status", "--porcelain", "--", ".", ":!src/eval/inference-results.md").isNotEmpty()) "-dirty" else ""
    }
}
